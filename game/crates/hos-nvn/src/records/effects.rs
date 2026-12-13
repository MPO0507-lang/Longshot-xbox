//! Event and counter commands normally take effect at replay. HOS_COND_RECORD can
//! instead snapshot a condition or clear its report word during recording.

use super::Record;
use crate::event::{ADD, hos_nvn_event_value};
use crate::{Read, Write};
use core::ffi::c_void;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

mod queries;
mod waits;

const REPORT_COUNTER: u32 = 5;
const CLEAR_BUF: u32 = 50;
const RENDER_COND: u32 = 42;
const COUNTER_WRITTEN: u64 = 1 << 32;

#[repr(C)]
#[derive(Clone, Copy)]
struct Event {
    gpu: u64,
    mode: u32,
    value: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Condition {
    mode: i32,
    snapped: i32,
    addr: u64,
    x: u64,
    y: u64,
}

const _: () = {
    assert!(size_of::<Record<Event>>() == 24);
    assert!(size_of::<Record<Condition>>() == 40);
    assert!(size_of::<Record<[u64; 2]>>() == 24 && size_of::<Record<[u64; 3]>>() == 32);
};

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_event(dst: &mut MaybeUninit<Record<Event>>, op: u32, gpu: u64, mode: u32, value: u32) {
    dst.write(Record::new(op, Event { gpu, mode, value }));
}

/// Update the value seen by queued waits and return the separate GPU write.
///
/// # Safety
/// The replay owns the event slot throughout. The synchronous guest reader
/// writes at most four bytes, retains no pointers and cannot reenter replay.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_signal(cmd: &Event, queued: &mut u32, first: u32, read: Read) -> u32 {
    if cmd.mode != ADD {
        *queued = cmd.value;
        return cmd.value;
    }
    // SAFETY: the four-byte reader is independent of the queue. An initial ADD
    // must sample guest memory twice, as the CPU may have changed it between reads.
    let guest = || unsafe { hos_nvn_event_value(cmd.gpu, read) };
    let old = if first != 0 { guest() } else { *queued };
    *queued = old.wrapping_add(cmd.value);
    guest().wrapping_add(cmd.value)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_transfer(dst: &mut MaybeUninit<Record<[u64; 3]>>, op: u32, x: &[u64; 8]) {
    // A clear ends with a 32-bit value and a zero pad. A copy ends with a 64-bit size.
    let last = if op == CLEAR_BUF { u64::from(x[3] as u32) } else { x[3] };
    dst.write(Record::new(op, [x[1], x[2], last]));
}

// Each slot is the entire address, not a boolean. Colliding addresses replace one another.
// The original table publishes no other data, so relaxed access is sufficient.
static FLAGS: [AtomicU64; 4096] = [const { AtomicU64::new(0) }; 4096];

fn flag(addr: u64) -> &'static AtomicU64 {
    &FLAGS[(addr >> 4) as usize & (FLAGS.len() - 1)]
}

/// # Safety
/// The synchronous read callback may fill up to the requested eight bytes, retaining no pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_condition(
    dst: &mut MaybeUninit<Record<Condition>>,
    x: &[u64; 8],
    timeline: i32,
    read: Read,
) {
    let addr = x[2];
    let mut cond = Condition { mode: x[1] as i32, addr, snapped: 0, x: 0, y: 0 };
    if timeline != 0 {
        // SAFETY: both words are initialized, including bytes left over by a partial guest read.
        unsafe {
            read(addr, (&raw mut cond.x).cast(), 8);
            read(addr.wrapping_add(16), (&raw mut cond.y).cast(), 8);
        }
        let slot = flag(addr);
        if (cond.x == 1 && cond.y == 0) || timeline == 3 {
            slot.store(addr, Relaxed);
        }
        cond.snapped = i32::from(timeline >= 2 || slot.load(Relaxed) == addr);
    }
    dst.write(Record::new(RENDER_COND, cond));
}

/// # Safety
/// The payload has len initialized bytes and is disjoint from the optional
/// result. The reader borrows its context and the two words synchronously,
/// updates only x and y, and returns normally without retaining any pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_condition(
    out: Option<&mut MaybeUninit<Condition>>,
    payload: *const u8,
    len: u32,
    context: *const c_void,
    read: unsafe extern "C" fn(*const c_void, u64, u64, &mut Condition),
) -> u32 {
    // SAFETY: Condition contains only integers. A truncated prefix is zero-extended.
    let mut r: Condition = unsafe { super::replay::read_padded(core::slice::from_raw_parts(payload, len as usize)) };
    if r.snapped == 0 {
        // SAFETY: both words start with their recorded values even when a read
        // fails. The planner's reader also marks all subsequent cuts inexact.
        unsafe { read(context, r.addr, r.addr.wrapping_add(16), &mut r) };
    }
    if let Some(out) = out {
        out.write(r);
    }
    u32::from(if r.mode == 0 { r.x == r.y } else { r.x != r.y })
}

/// # Safety
/// The synchronous write callback reads the supplied word only during the call.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_counter(
    dst: &mut MaybeUninit<Record<[u64; 2]>>,
    op: u32,
    x: &[u64; 8],
    timeline: i32,
    write: Write,
) {
    let mut kind = u64::from(x[1] as u32);
    let addr = if op == REPORT_COUNTER { x[2] } else { 0 };
    if op == REPORT_COUNTER && timeline != 0 && timeline != 2 && flag(addr).load(Relaxed) == addr {
        let zero = 0u64;
        // SAFETY: the live local supplies eight bytes. The C path marks the report even on a failed write.
        unsafe { write(addr, (&raw const zero).cast(), 8) };
        kind |= COUNTER_WRITTEN;
    }
    dst.write(Record::new(op, [kind, addr]));
}
