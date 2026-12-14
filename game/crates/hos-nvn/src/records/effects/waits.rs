//! Wait and capture decisions for replay and the threaded renderer.
//! A signal closes every matching wait. Unmet waits delay presentation only
//! after the CPU has signalled their address at least once.

use super::{Event, REPORT_COUNTER, SAMPLES_PASSED};
use crate::records::{
    END, Header,
    replay::{read_padded, read_payload},
};
use core::ffi::c_void;
use core::mem::MaybeUninit;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

const WAIT_EVENT: u32 = 48;

impl Event {
    fn met(self, have: u32) -> bool {
        if self.mode == 0 { have == self.value } else { have.wrapping_sub(self.value) as i32 >= 0 }
    }
}

#[repr(C)]
struct WaitResult {
    have: u32,
    action: u32,
}

const UNMET: u32 = 0;
const READY: u32 = 1;
const RECAPTURE: u32 = 2;
const SKIP: u32 = 3;
const CHECK_CAPTURE: u32 = 4;

#[repr(C)]
struct WaitCommand {
    event: Event,
    have: u32,
    action: u32,
}

const _: () = assert!(size_of::<WaitCommand>() == 24);

/// Decide how to replay this wait. The renderer applies pending signals before
/// entering and checks the capture epoch afterwards, outside this call. A
/// resumed wait can block again if its value changed, but already had its
/// chance to recapture. A replay without queue ordering skips an unmet wait.
///
/// # Safety
/// At least min(bytes, 16) payload bytes are readable, with arbitrary alignment.
/// The synchronous read cannot unwind. No command borrow survives the read.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_wait_command(
    payload: *const u8,
    bytes: u32,
    suspendable: u32,
    resumed: u32,
    read: extern "C" fn(u64) -> u32,
) -> WaitCommand {
    // SAFETY: the command holds integer words, zero-filled when short.
    let event: Event = unsafe { read_payload(payload, bytes) };
    let have = read(event.gpu);
    let action = match (event.met(have), suspendable != 0, resumed != 0) {
        (false, false, _) => SKIP,
        (false, true, _) => UNMET,
        (true, true, false) => CHECK_CAPTURE,
        (true, _, _) => READY,
    };
    WaitCommand { event, have, action }
}

/// # Safety
/// The payload has at least min(bytes, 16) readable bytes. The synchronous
/// callbacks neither unwind nor retain the command. Read on every retry since
/// guest memory can satisfy a wait without a counted signal.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_wait(
    payload: *const u8,
    bytes: u32,
    read: extern "C" fn(u64) -> u32,
    recapture: Option<extern "C" fn(u64) -> i32>,
) -> WaitResult {
    // SAFETY: the command may be short or unaligned. All Event bits are valid.
    let wait: Event = unsafe { read_payload(payload, bytes) };
    let have = read(wait.gpu);
    let action = if !wait.met(have) {
        UNMET
    } else if recapture.is_some_and(|check| check(wait.gpu) != 0) {
        RECAPTURE
    } else {
        READY
    };
    WaitResult { have, action }
}

struct Waits {
    last: HashMap<u64, u32>,
    // Only live waits are indexed. Each address owns a bit for each of its slots.
    pending: HashMap<u64, [u64; 4]>,
    slots: [Option<Event>; 256],
    next: u8,
    cpu_open: usize,
    #[cfg(test)]
    visited: usize,
}

impl Waits {
    fn new() -> Self {
        Self {
            last: HashMap::new(),
            pending: HashMap::new(),
            slots: [None; 256],
            next: 0,
            cpu_open: 0,
            #[cfg(test)]
            visited: 0,
        }
    }

    // Keep the hash table operations out of the scan over non-wait commands.
    #[inline(never)]
    fn note(&mut self, wait: Event) {
        let have = self.last.get(&wait.gpu);
        if have.is_some_and(|&value| wait.met(value)) {
            return; // the submit's capture already covers it
        }
        let i = usize::from(self.next);
        self.next = self.next.wrapping_add(1);
        let bit = 1u64 << (i % 64);
        if let Some(old) = self.slots[i].replace(wait) {
            let mask = self.pending.get_mut(&old.gpu).expect("open wait indexed");
            mask[i / 64] &= !bit;
            if *mask == [0; 4] {
                self.pending.remove(&old.gpu);
            }
            self.cpu_open -= usize::from(self.last.contains_key(&old.gpu));
        }
        self.pending.entry(wait.gpu).or_default()[i / 64] |= bit;
        self.cpu_open += usize::from(have.is_some());
    }

    fn signal(&mut self, gpu: u64, value: u32) -> bool {
        let known = self.last.insert(gpu, value).is_some();
        let Some(mask) = self.pending.get_mut(&gpu) else { return false };
        let mut met = false;
        for (group, word) in mask.iter_mut().enumerate() {
            let mut bits = *word;
            while bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let slot = &mut self.slots[group * 64 + bit];
                #[cfg(test)]
                {
                    self.visited += 1;
                }
                if slot.expect("indexed wait open").met(value) {
                    *word &= !(1u64 << bit);
                    *slot = None;
                    self.cpu_open -= usize::from(known);
                    met = true;
                } else if !known {
                    self.cpu_open += 1;
                }
            }
        }
        if *mask == [0; 4] {
            self.pending.remove(&gpu);
        }
        met
    }
}

// One renderer per process. submit_order_mu orders the surrounding capture
// and enqueue. Present only needs the result after the last submission or signal.
static PENDING: AtomicBool = AtomicBool::new(false);

fn waits() -> MutexGuard<'static, Waits> {
    static WAITS: LazyLock<Mutex<Waits>> = LazyLock::new(|| Mutex::new(Waits::new()));
    WAITS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Inspect submitted commands once. Abandon only the optional report list if
/// growth fails. The renderer can walk the reports at replay, but waits must
/// always be known before the next CPU signal.
///
/// # Safety
/// For positive n, handles names n readable words. Each nonzero handle points
/// to a stable, complete END-terminated host recording. Wait and report fields
/// are initialized. The synchronous append callback may grow its own vector,
/// cannot reenter the scheduler or throw, and retains no references.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_capture_submit(
    handles: *const u64,
    n: i32,
    list: *mut c_void,
    append: unsafe extern "C" fn(*mut c_void, *const u64, usize) -> i32,
) -> i32 {
    let mut listing = !list.is_null();
    let mut state = None;
    // A submission with no reports need not allocate or initialize scratch storage.
    let mut reports = [MaybeUninit::<[u64; 3]>::uninit(); 32];
    let mut count = 0;
    for cb in 0..n {
        // SAFETY: n bounds the handle array. A zero handle denotes a skipped buffer.
        let base = unsafe { handles.add(cb as usize).read_unaligned() } as *const u8;
        if base.is_null() {
            continue;
        }
        let mut offset = 0usize;
        loop {
            // SAFETY: the caller retains all complete records through END.
            let h = unsafe { base.add(offset).cast::<Header>().read_unaligned() };
            if h.op == END {
                break;
            }
            let Some(len) = (h.size as usize).checked_sub(size_of::<Header>()) else {
                listing = false;
                break;
            };
            if h.op == WAIT_EVENT || (listing && h.op == REPORT_COUNTER) {
                // SAFETY: only the two integer words are observed, never record padding.
                let src = unsafe {
                    core::slice::from_raw_parts(base.add(offset + size_of::<Header>()), len.min(size_of::<Event>()))
                };
                if h.op == WAIT_EVENT {
                    // SAFETY: every bit pattern of Event is valid.
                    state.get_or_insert_with(waits).note(unsafe { read_padded(src) });
                } else {
                    // SAFETY: a counter is two u64s. Compare the entire type to exclude written flags.
                    let [kind, addr] = unsafe { read_padded::<[u64; 2]>(src) };
                    if kind == SAMPLES_PASSED {
                        if count >= reports.len() {
                            // SAFETY: all triples are initialized and the vector is still live.
                            listing = unsafe { append(list, reports.as_ptr().cast(), reports.len()) != 0 };
                            count = 0;
                        }
                        if listing {
                            reports[count].write([cb as u64, offset as u64, addr]);
                            count += 1;
                        }
                    }
                }
            }
            offset += h.size as usize;
        }
    }
    if let Some(state) = state {
        PENDING.store(state.cpu_open != 0, Ordering::Release);
    }
    if count != 0 {
        // SAFETY: exactly count triples are initialized. A refusal disables further writes.
        return unsafe { append(list, reports.as_ptr().cast(), count) };
    }
    i32::from(listing)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_capture_signal(gpu: u64, value: u32) -> i32 {
    let mut state = waits();
    let capture = state.signal(gpu, value);
    PENDING.store(state.cpu_open != 0, Ordering::Release);
    i32::from(capture)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_capture_pending() -> i32 {
    i32::from(PENDING.load(Ordering::Acquire))
}

/// First report at or after the stopped command. Offsets can exceed 4 GiB.
pub(super) fn first_report(reports: &[[u64; 3]], cb: u64, offset: u64) -> usize {
    if cb == 0 && offset == 0 {
        return 0;
    }
    reports.partition_point(|&[buffer, at, _]| (buffer, at) < (cb, offset))
}

/// Word offset for replay's comparison of the listed and walked reports.
///
/// # Safety
/// The caller lends count fully initialized triples ordered by buffer and offset.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_report_first(words: *const u64, count: usize, cb: u64, offset: u64) -> usize {
    if count == 0 {
        return 0;
    }
    // SAFETY: arrays have the same alignment and stride as the three vector words.
    let reports = unsafe { core::slice::from_raw_parts(words.cast::<[u64; 3]>(), count) };
    3 * first_report(reports, cb, offset)
}

#[test]
fn signals_visit_only_their_own_slots() {
    let mut waits = Waits::new();
    assert!(!waits.signal(0, 0));
    for gpu in 1..=4096 {
        waits.note(Event { gpu, mode: 0, value: 1 });
    }
    assert_eq!(waits.pending.len(), 256);
    assert!(!waits.signal(1, 1));
    assert_eq!(waits.visited, 0);
    assert!(waits.signal(4096, 1));
    assert_eq!(waits.visited, 1);
    for _ in 0..256 {
        waits.note(Event { gpu: 0, mode: 0, value: 1 });
    }
    assert_eq!(waits.pending.len(), 1);
    assert_eq!(waits.cpu_open, 256);
    assert!(waits.signal(0, 1));
    assert_eq!(waits.visited, 257);
    assert!(waits.pending.is_empty());
    assert_eq!(waits.cpu_open, 0);
}
