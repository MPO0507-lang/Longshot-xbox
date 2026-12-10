//! Reconnecting, non-blocking RecompLauncher channel state machine (`SPEC.md` v1).

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::time::{Duration, Instant};

use crate::protocol::{CONSOLE_ID, GAME_ID, Incoming, Outgoing, SDK_VERSION, parse_incoming};
use crate::transport::{Connector, Pipe};

/// Minimum interval between reconnect attempts (2 seconds, per `SPEC.md`).
pub const RECONNECT_NS: i64 = 2_000_000_000;

/// Minimum interval between rich presence updates (5 seconds, per `SPEC.md`).
pub const PRESENCE_MIN_NS: i64 = 5_000_000_000;

/// Maximum time spent flushing queued messages on shutdown (250 ms, matching `rl_achievements.c`).
pub const SHUTDOWN_FLUSH_MAX: Duration = Duration::from_millis(250);

/// Maximum queued durable messages before oldest entries are dropped (`RL_QUEUE_MAX` in `rl_achievements.c`).
const MAX_QUEUED: usize = 4096;

/// Maximum buffered incoming line length before the read buffer is cleared (`RL_MAX_LINE` in `rl_achievements.c`).
const MAX_INCOMING_LINE: usize = 256 * 1024;

struct PendingWrite {
    bytes: Vec<u8>,
    offset: usize,
    durable: bool,
}

/// Manages the local pipe connection to RecompLauncher.
pub struct Channel {
    connector: Box<dyn Connector>,
    version: Option<String>,
    pipe: Option<Box<dyn Pipe>>,
    attempted_initial: bool,
    last_connect_ns: i64,
    in_flight: Option<PendingWrite>,
    durable_queue: VecDeque<Vec<u8>>,
    live_queue: VecDeque<Vec<u8>>,
    read_buf: Vec<u8>,
    quiet: bool,
    last_presence: Option<String>,
    last_presence_ns: i64,
}

impl Channel {
    /// Creates a new channel that will connect lazily on its first [`step`](Self::step).
    #[must_use]
    pub fn new(connector: Box<dyn Connector>, version: Option<String>) -> Self {
        Self {
            connector,
            version,
            pipe: None,
            attempted_initial: false,
            last_connect_ns: i64::MIN / 2,
            in_flight: None,
            durable_queue: VecDeque::new(),
            live_queue: VecDeque::new(),
            read_buf: Vec::new(),
            quiet: false,
            last_presence: None,
            last_presence_ns: i64::MIN / 2,
        }
    }

    /// Whether the launcher has sent `quiet` (telling the game to hide its own toasts).
    #[must_use]
    pub fn is_quiet(&self) -> bool {
        self.quiet
    }

    /// Whether a pipe connection is currently open.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.pipe.is_some()
    }

    /// Queues a durable message (`event`, `save_loaded`, `casual`, `lboard`).
    pub fn send(&mut self, msg: &Outgoing) {
        let bytes = msg.to_json_line();
        if msg.is_durable() {
            if self.durable_queue.len() >= MAX_QUEUED {
                self.durable_queue.pop_front();
            }
            self.durable_queue.push_back(bytes);
        } else if self.pipe.is_some() {
            self.live_queue.push_back(bytes);
        }
    }

    /// Sends a rich presence line if it changed and at least [`PRESENCE_MIN_NS`] elapsed since the last send.
    pub fn set_presence(&mut self, text: &str, now_ns: i64) {
        if self.last_presence.as_deref() == Some(text) {
            return;
        }
        if now_ns.saturating_sub(self.last_presence_ns) < PRESENCE_MIN_NS {
            return;
        }
        self.last_presence = Some(text.to_owned());
        self.last_presence_ns = now_ns;
        if self.pipe.is_some() {
            self.live_queue.push_back(Outgoing::Presence { text: text.to_owned() }.to_json_line());
        }
    }

    /// Drives reconnects, outgoing writes, and incoming reads without blocking.
    pub fn step(&mut self, now_ns: i64) {
        if self.pipe.is_none() {
            if now_ns.saturating_sub(self.last_connect_ns) < RECONNECT_NS {
                return;
            }
            self.last_connect_ns = now_ns;
            let wait_busy = !self.attempted_initial;
            self.attempted_initial = true;
            if let Ok(pipe) = self.connector.connect(wait_busy) {
                self.pipe = Some(pipe);
                self.read_buf.clear();
                self.live_queue.clear();
                // Tell the new connection what the player is doing (matches rl_achievements.c).
                self.last_presence = None;
                self.last_presence_ns = i64::MIN / 2;
                let hello = Outgoing::Hello {
                    sdk: SDK_VERSION,
                    console: CONSOLE_ID.to_owned(),
                    memory: false,
                    game: Some(GAME_ID.to_owned()),
                    version: self.version.clone(),
                };
                self.in_flight = Some(PendingWrite { bytes: hello.to_json_line(), offset: 0, durable: false });
            } else {
                return;
            }
        }

        if !self.flush_writes() {
            self.disconnect();
            return;
        }
        if !self.drain_reads() {
            self.disconnect();
            return;
        }
        // Flush any immediate responses queued while processing incoming messages (e.g. `list_ok`).
        if (!self.live_queue.is_empty() || self.in_flight.is_some()) && !self.flush_writes() {
            self.disconnect();
        }
    }

    /// Gives queued outgoing lines up to `max_wait` to finish writing before shutdown (`rl_achievements.c`).
    pub fn flush_on_shutdown(&mut self, max_wait: Duration) {
        let deadline = Instant::now() + max_wait;
        while self.pipe.is_some() && (self.in_flight.is_some() || !self.durable_queue.is_empty()) {
            if !self.flush_writes() {
                self.disconnect();
                break;
            }
            if self.in_flight.is_none() && self.durable_queue.is_empty() {
                break;
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn flush_writes(&mut self) -> bool {
        let Some(pipe) = self.pipe.as_mut() else {
            return false;
        };
        loop {
            if self.in_flight.is_none() {
                if let Some(bytes) = self.durable_queue.pop_front() {
                    self.in_flight = Some(PendingWrite { bytes, offset: 0, durable: true });
                } else if let Some(bytes) = self.live_queue.pop_front() {
                    self.in_flight = Some(PendingWrite { bytes, offset: 0, durable: false });
                } else {
                    return true;
                }
            }
            let Some(pending) = self.in_flight.as_mut() else {
                return true;
            };
            match pipe.write_nb(&pending.bytes[pending.offset..]) {
                Ok(0) => return false,
                Ok(n) => {
                    pending.offset += n;
                    if pending.offset >= pending.bytes.len() {
                        self.in_flight = None;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return true,
                Err(_) => return false,
            }
        }
    }

    fn drain_reads(&mut self) -> bool {
        let mut chunk = [0u8; 512];
        loop {
            let Some(pipe) = self.pipe.as_mut() else {
                return false;
            };
            match pipe.read_nb(&mut chunk) {
                Ok(0) => return false,
                Ok(n) => {
                    if self.read_buf.len() + n > MAX_INCOMING_LINE {
                        self.read_buf.clear();
                    }
                    self.read_buf.extend_from_slice(&chunk[..n]);
                    self.process_lines();
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return true,
                Err(_) => return false,
            }
        }
    }

    fn process_lines(&mut self) {
        while let Some(pos) = self.read_buf.iter().position(|&b| b == b'\n') {
            let line = String::from_utf8_lossy(&self.read_buf[..pos]).into_owned();
            self.read_buf.drain(..=pos);
            match parse_incoming(&line) {
                Some(Incoming::Quiet) => self.quiet = true,
                Some(Incoming::List) => {
                    let reply = Outgoing::ListOk { rules: 0, boards: 0, presence: false };
                    self.live_queue.push_back(reply.to_json_line());
                }
                Some(Incoming::Other(_)) | None => {}
            }
        }
    }

    fn disconnect(&mut self) {
        self.pipe = None;
        self.live_queue.clear();
        self.read_buf.clear();
        // Per SPEC.md: if a durable line was cut off mid-way, re-queue the whole line on reconnect.
        if let Some(pending) = self.in_flight.take()
            && pending.durable
        {
            self.durable_queue.push_front(pending.bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct MockState {
        written: Vec<u8>,
        to_read: VecDeque<u8>,
        fail_after_bytes: Option<usize>,
        connects: usize,
        refuse_connect: bool,
    }

    struct MockPipe(Arc<Mutex<MockState>>);

    impl Pipe for MockPipe {
        fn read_nb(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut st = self.0.lock().unwrap();
            if st.to_read.is_empty() {
                return Err(io::Error::from(ErrorKind::WouldBlock));
            }
            let n = buf.len().min(st.to_read.len());
            for slot in &mut buf[..n] {
                *slot = st.to_read.pop_front().unwrap();
            }
            Ok(n)
        }

        fn write_nb(&mut self, data: &[u8]) -> io::Result<usize> {
            let mut st = self.0.lock().unwrap();
            if let Some(limit) = st.fail_after_bytes {
                if limit == 0 {
                    return Err(io::Error::from(ErrorKind::BrokenPipe));
                }
                let take = data.len().min(limit);
                st.written.extend_from_slice(&data[..take]);
                st.fail_after_bytes = Some(limit - take);
                return Ok(take);
            }
            st.written.extend_from_slice(data);
            Ok(data.len())
        }
    }

    struct MockConnector(Arc<Mutex<MockState>>);

    impl Connector for MockConnector {
        fn connect(&mut self, _wait_busy: bool) -> io::Result<Box<dyn Pipe>> {
            let mut st = self.0.lock().unwrap();
            if st.refuse_connect {
                return Err(io::Error::from(ErrorKind::ConnectionRefused));
            }
            st.connects += 1;
            Ok(Box::new(MockPipe(Arc::clone(&self.0))))
        }
    }

    #[test]
    fn queues_durable_messages_until_connected_and_handles_quiet() {
        let state = Arc::new(Mutex::new(MockState { refuse_connect: true, ..Default::default() }));
        let mut ch = Channel::new(Box::new(MockConnector(Arc::clone(&state))), Some("4.1.0".into()));

        ch.send(&Outgoing::SaveLoaded { frame: 10 });
        ch.send(&Outgoing::Event { name: "story_deku_tree".into(), frame: 20, earlier: false });
        ch.set_presence("Kokiri Forest", 100);
        ch.step(100);
        assert!(!ch.is_connected());

        {
            let mut st = state.lock().unwrap();
            st.refuse_connect = false;
            st.to_read.extend(b"{\"t\":\"quiet\"}\n");
        }
        ch.step(100 + RECONNECT_NS);
        assert!(ch.is_connected());
        assert!(ch.is_quiet());

        let lines: Vec<serde_json::Value> = String::from_utf8(state.lock().unwrap().written.clone())
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0]["t"], "hello");
        assert_eq!(lines[1]["t"], "save_loaded");
        assert_eq!(lines[2]["t"], "event");
        assert_eq!(lines[2]["name"], "story_deku_tree");
    }

    #[test]
    fn resends_whole_durable_line_when_cut_mid_write() {
        let state = Arc::new(Mutex::new(MockState::default()));
        let mut ch = Channel::new(Box::new(MockConnector(Arc::clone(&state))), None);
        ch.step(0);
        assert!(ch.is_connected());
        state.lock().unwrap().written.clear();

        // Allow only 10 bytes of the durable event to go through, then break the pipe.
        state.lock().unwrap().fail_after_bytes = Some(10);
        ch.send(&Outgoing::Event { name: "story_ganon".into(), frame: 99, earlier: false });
        ch.step(1);
        assert!(!ch.is_connected());

        // Reconnect after 2 seconds; the entire event line must be sent whole.
        {
            let mut st = state.lock().unwrap();
            st.written.clear();
            st.fail_after_bytes = None;
        }
        ch.step(1 + RECONNECT_NS);
        assert!(ch.is_connected());
        let lines: Vec<serde_json::Value> = String::from_utf8(state.lock().unwrap().written.clone())
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["t"], "hello");
        assert_eq!(lines[1]["t"], "event");
        assert_eq!(lines[1]["name"], "story_ganon");
    }

    #[test]
    fn replies_list_ok_and_resends_presence_after_reconnect() {
        let state = Arc::new(Mutex::new(MockState::default()));
        state.lock().unwrap().to_read.extend(b"{\"t\":\"list\",\"achievements\":[]}\n");
        let mut ch = Channel::new(Box::new(MockConnector(Arc::clone(&state))), Some("4.1.0".into()));
        ch.step(0);
        ch.set_presence("KokiriForest_Child (Child) · 3 Hearts", 10);
        ch.step(20);

        let first_lines: Vec<serde_json::Value> = String::from_utf8(state.lock().unwrap().written.clone())
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(first_lines[0]["t"], "hello");
        assert_eq!(first_lines[1]["t"], "list_ok");
        assert_eq!(first_lines[1]["rules"], 0);
        assert_eq!(first_lines[1]["boards"], 0);
        assert_eq!(first_lines[1]["presence"], false);
        assert_eq!(first_lines[2]["t"], "presence");

        // Force disconnect and reconnect; the same presence string must be re-sent to the new connection.
        ch.disconnect();
        state.lock().unwrap().written.clear();
        ch.step(RECONNECT_NS + 100);
        ch.set_presence("KokiriForest_Child (Child) · 3 Hearts", RECONNECT_NS + 110);
        ch.step(RECONNECT_NS + 120);

        let second_lines: Vec<serde_json::Value> = String::from_utf8(state.lock().unwrap().written.clone())
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(second_lines[0]["t"], "hello");
        assert_eq!(second_lines[1]["t"], "presence");
        assert_eq!(second_lines[1]["text"], "KokiriForest_Child (Child) · 3 Hearts");
    }
}
