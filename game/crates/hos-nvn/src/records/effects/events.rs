//! Event state in replay order. The synchronous scheduler owns it under
//! sync_order_mu. In threaded mode only the render job thread accesses it.
//! CPU enqueue has a separate mailbox and never borrows this map.

use super::{ADD, Event, Read, hos_nvn_event_value, read_payload};
use crate::records::replay::CpuSignal;
use std::collections::HashMap;

const CPU_KNOWN: u32 = 1;
const HAS_VALUE: u32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
struct Status {
    value: u32,
    flags: u32,
}

#[derive(Default)]
struct Events {
    slots: HashMap<u64, Status>,
}

impl Events {
    fn slot(&mut self, gpu: u64) -> Option<&mut Status> {
        // Never fail an overwrite at capacity. Only inserting a new key
        // needs a reservation, before any guest read or value change.
        if self.slots.len() == self.slots.capacity() {
            if self.slots.contains_key(&gpu) {
                return self.slots.get_mut(&gpu);
            }
            self.slots.try_reserve(1).ok()?;
        }
        Some(self.slots.entry(gpu).or_default())
    }

    fn apply(&mut self, signals: &[CpuSignal], flags: u32) -> bool {
        for signal in signals {
            let Some(slot) = self.slot(signal.gpu) else { return false };
            if flags & HAS_VALUE != 0 {
                slot.value = signal.value;
            }
            slot.flags |= flags;
        }
        true
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_events_create() -> Box<Events> {
    Box::default()
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_events_destroy(_events: Box<Events>) {}

/// Threaded CPU signals mark membership before taking the capture, then
/// publish the value. Synchronous delivery combines both for each entry.
/// On reservation failure the prefix remains applied. Replaying the whole
/// pending batch is safe because these are absolute stores.
///
/// # Safety
/// The replay has exclusive access. A nonempty batch contains count readable
/// signals, kept alive by the caller until this function returns.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_events_apply(
    events: &mut Events,
    batch: *const CpuSignal,
    count: usize,
    flags: u32,
) -> i32 {
    if count == 0 {
        return 1;
    }
    if flags == 0 || flags & !(CPU_KNOWN | HAS_VALUE) != 0 {
        return 0;
    }
    // SAFETY: the pending owner is separate and stays locked until ACK.
    let signals = unsafe { core::slice::from_raw_parts(batch, count) };
    i32::from(events.apply(signals, flags))
}

// A status lookup never samples guest memory or creates a tracked event.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_events_status(events: &Events, gpu: u64) -> Status {
    events.slots.get(&gpu).copied().unwrap_or_default()
}

/// # Safety
/// The replay holds this owner, min(bytes, 16) readable command bytes
/// and one writable output. The synchronous reader may write four bytes,
/// cannot unwind, and cannot mutate or destroy the replay state.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_events_signal(
    events: *mut Events,
    payload: *const u8,
    bytes: u32,
    read: Read,
    out: *mut CpuSignal,
) -> i32 {
    // SAFETY: copy the integer command before entering any guest callback.
    let cmd: Event = unsafe { read_payload(payload, bytes) };
    // SAFETY: exclusive replay access. The borrow ends before either read.
    let Some(slot) = (unsafe { (*events).slot(cmd.gpu) }) else { return 0 };
    let first = slot.flags & HAS_VALUE == 0;
    slot.flags |= HAS_VALUE;
    if cmd.mode != ADD {
        slot.value = cmd.value;
    } else if !first {
        slot.value = slot.value.wrapping_add(cmd.value);
    }

    // A first ADD samples guest memory twice. The stream value is updated
    // before the second read, whose value may already differ from the first.
    // SAFETY: the synchronous reader writes at most four bytes.
    let guest = || unsafe { hos_nvn_event_value(cmd.gpu, read) };
    if cmd.mode == ADD && first {
        let value = guest().wrapping_add(cmd.value);
        // SAFETY: the callback ended. Reacquire the slot by key.
        let Some(slot) = (unsafe { (*events).slots.get_mut(&cmd.gpu) }) else { return 0 };
        slot.value = value;
    }
    let value = if cmd.mode == ADD { guest().wrapping_add(cmd.value) } else { cmd.value };
    // SAFETY: the output is unborrowed and writable until return.
    unsafe { out.write(CpuSignal { gpu: cmd.gpu, value, reserved: 0 }) };
    1
}

#[test]
fn cpu_membership_precedes_capture_and_keeps_the_last_value() {
    let mut events = Events::default();
    let a = CpuSignal { gpu: 1, value: 7, reserved: 0 };
    let b = CpuSignal { gpu: 1 + (1 << 32), value: 0, reserved: 0 };
    let status = hos_nvn_events_status;
    assert_eq!(status(&events, a.gpu), Status::default());
    assert!(events.slots.is_empty());
    assert!(events.apply(&[a], HAS_VALUE));
    let next = CpuSignal { value: 42, ..a };
    assert!(events.apply(&[next, b], CPU_KNOWN));
    assert_eq!(status(&events, a.gpu), Status { value: 7, flags: CPU_KNOWN | HAS_VALUE });
    assert_eq!(status(&events, b.gpu), Status { value: 0, flags: CPU_KNOWN });
    assert!(events.apply(&[next, b], HAS_VALUE));
    assert_eq!(status(&events, a.gpu).value, 42);
    assert_eq!(status(&events, b.gpu).flags, CPU_KNOWN | HAS_VALUE);
    let capacity = events.slots.capacity();
    for _ in 0..4096 {
        assert!(events.apply(&[a, b, next], CPU_KNOWN | HAS_VALUE));
    }
    assert_eq!(events.slots.capacity(), capacity);
    assert_eq!(status(&events, a.gpu).value, 42);
}
