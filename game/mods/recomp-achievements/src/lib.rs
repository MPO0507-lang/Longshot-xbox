//! Recomp Achievements system mod (`system/recomp-achievements`): reports live achievement events, leaderboard
//! records, and rich presence to RecompLauncher over its local JSON-lines channel (`RL_SESSION`), or locally in
//! standalone Test Mode (`RL_ACH_TEST`).
//!
//! When neither `RL_SESSION` nor `RL_ACH_TEST` is set, the mod stays dormant and performs no per-frame flag reads or
//! I/O.

pub mod catalog;
pub mod channel;
pub mod protocol;
pub mod test_mode;
pub mod tracker;
pub mod transport;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use api::mods::{Mod, ModCx, ModError};
use api::services::ModApi;

use crate::catalog::FlagReader;
use crate::channel::{Channel, SHUTDOWN_FLUSH_MAX};
use crate::protocol::Outgoing;
use crate::test_mode::{DEFAULT_LOG_FILE, TestLogger};
use crate::tracker::{PlaySnapshot, Tracker};
use crate::transport::SystemConnector;

/// The system mod's id.
pub const ID: &str = "system/recomp-achievements";

/// Set while RecompLauncher has asked the game to hide its own achievement toasts (`{"t":"quiet"}`).
static QUIET: AtomicBool = AtomicBool::new(false);

/// Whether RecompLauncher is actively rendering unlock toasts and requested the game stay quiet.
#[must_use]
pub fn is_quiet() -> bool {
    QUIET.load(Ordering::Relaxed)
}

#[derive(Default)]
enum Backend {
    #[default]
    Dormant,
    Launcher(Channel),
    Test(TestLogger),
}

/// Built-in system mod bridging Longshot's game flags to RecompLauncher's Recomp Achievements channel.
#[derive(Default)]
pub struct RecompAchievements {
    backend: Backend,
    tracker: Tracker,
}

struct ApiFlags<'a, 'b> {
    api: &'a ModApi<'b>,
}

impl FlagReader for ApiFlags<'_, '_> {
    fn get(&self, name: &str) -> Option<i64> {
        self.api.flag_get(name).ok().flatten()
    }

    fn evaluate(&self, name: &str) -> Option<bool> {
        self.api.flag_evaluate(name).ok().flatten()
    }

    fn enum_value(&self, name: &str) -> Option<String> {
        self.api.flag_enum_value(name).ok().flatten()
    }
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

fn cheats_active() -> bool {
    game_core::debug::tools_on()
        || game_core::debug::hearts_protected()
        || game_core::debug::invincible()
        || game_core::debug::flight()
        || game_core::debug::free_camera()
        || game_core::debug::speed_percent() != 100
        || game_core::debug::queued_actions() > 0
}

fn parse_host_version(raw: &str) -> Option<String> {
    let token = raw.split_whitespace().next()?;
    let trimmed = token.strip_prefix('v').unwrap_or(token);
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn game_version() -> Option<String> {
    parse_host_version(&host_sys::info::version())
}

impl Mod for RecompAchievements {
    fn start(&mut self, cx: &mut ModCx<'_>) -> Result<(), ModError> {
        cx.api.require(api::bindings::Permission::StateRead)?;
        QUIET.store(false, Ordering::Relaxed);
        self.tracker = Tracker::new();

        if let Some(session) = non_empty_env("RL_SESSION") {
            let connector = Box::new(SystemConnector::new(session));
            let mut ch = Channel::new(connector, game_version());
            ch.step(host_sys::time::now_ns());
            QUIET.store(ch.is_quiet(), Ordering::Relaxed);
            self.backend = Backend::Launcher(ch);
            host_sys::log::info("recomp-achievements: RecompLauncher channel armed (RL_SESSION)");
        } else if let Some(test_spec) = non_empty_env("RL_ACH_TEST").filter(|v| v != "0") {
            let log_path =
                non_empty_env("RL_ACH_TEST_LOG").map_or_else(|| PathBuf::from(DEFAULT_LOG_FILE), PathBuf::from);
            self.backend = Backend::Test(TestLogger::new(&test_spec, log_path));
        } else {
            self.backend = Backend::Dormant;
        }
        Ok(())
    }

    fn frame(&mut self, cx: &mut ModCx<'_>) {
        if matches!(self.backend, Backend::Dormant) {
            return;
        }
        let Ok(state) = cx.api.game_state() else {
            return;
        };
        let snap = PlaySnapshot {
            frame: cx.api.frame_no(),
            mode: state.mode,
            map: state.map,
            age: state.age,
            cheats_active: cheats_active(),
            gameplay_mod_active: cx.api.has_gameplay_mod(),
        };
        let reader = ApiFlags { api: &cx.api };
        let (messages, presence) = self.tracker.step(&snap, &reader);
        let now_ns = host_sys::time::now_ns();

        match &mut self.backend {
            Backend::Dormant => {}
            Backend::Launcher(ch) => {
                for msg in &messages {
                    ch.send(msg);
                }
                if let Some(text) = presence.as_deref() {
                    ch.set_presence(text, now_ns);
                }
                ch.step(now_ns);
                QUIET.store(ch.is_quiet(), Ordering::Relaxed);
            }
            Backend::Test(logger) => {
                for msg in &messages {
                    logger.log(msg);
                }
                if let Some(text) = presence {
                    logger.log(&Outgoing::Presence { text });
                }
            }
        }
    }

    fn stop(&mut self, _cx: &mut ModCx<'_>) {
        match &mut self.backend {
            Backend::Dormant => {}
            Backend::Launcher(ch) => ch.flush_on_shutdown(SHUTDOWN_FLUSH_MAX),
            Backend::Test(logger) => logger.close(),
        }
        self.backend = Backend::Dormant;
        self.tracker = Tracker::new();
        QUIET.store(false, Ordering::Relaxed);
    }
}

api::native_mod!(RecompAchievements::default());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parses_with_expected_id_and_permission() {
        let m = manifest();
        assert_eq!(m.id, ID);
        assert!(m.permissions.contains(&"state.read"));
    }

    #[test]
    fn parses_host_release_version() {
        assert_eq!(parse_host_version("v4.1.0 (source abcd1234)").as_deref(), Some("4.1.0"));
        assert_eq!(parse_host_version("4.2.0-nightly (source 1234)").as_deref(), Some("4.2.0-nightly"));
        assert_eq!(parse_host_version(""), None);
    }

    #[cfg(unix)]
    #[test]
    fn end_to_end_unix_socket_handshake_events_and_quiet() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixListener;
        use std::time::Duration;

        let sock_path = std::env::temp_dir().join(format!("longshot-rl-e2e-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock_path);
        let listener = UnixListener::bind(&sock_path).expect("bind unix socket");

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept client");
            stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            stream.write_all(b"{\"t\":\"quiet\"}\n").unwrap();
            stream.flush().unwrap();

            let mut reader = BufReader::new(stream);
            let mut received = Vec::new();
            for _ in 0..4 {
                let mut line = String::new();
                let n = reader.read_line(&mut line).expect("read json line");
                if n == 0 {
                    break;
                }
                received.push(serde_json::from_str::<serde_json::Value>(line.trim()).unwrap());
            }
            received
        });

        let mut ch = Channel::new(
            Box::new(SystemConnector::new(sock_path.to_string_lossy().into_owned())),
            Some("4.1.0".into()),
        );
        ch.step(0);
        assert!(ch.is_connected());
        ch.send(&Outgoing::SaveLoaded { frame: 10 });
        ch.send(&Outgoing::Event { name: "story_deku_tree".into(), frame: 70, earlier: false });
        ch.send(&Outgoing::Lboard { id: 1, value: 1650, frame: 130 });
        // Drive reads/writes briefly until quiet arrives from the peer thread.
        for i in 1..=20 {
            ch.step(i * 10_000_000);
            if ch.is_quiet() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(ch.is_quiet(), "expected launcher quiet message");

        let msgs = server.join().expect("server thread");
        assert_eq!(msgs[0]["t"], "hello");
        assert_eq!(msgs[0]["game"], "longshot");
        assert_eq!(msgs[1]["t"], "save_loaded");
        assert_eq!(msgs[2]["t"], "event");
        assert_eq!(msgs[2]["name"], "story_deku_tree");
        assert_eq!(msgs[3]["t"], "lboard");
        assert_eq!(msgs[3]["id"], 1);
        assert_eq!(msgs[3]["value"], 1650);

        let _ = std::fs::remove_file(&sock_path);
    }
}
