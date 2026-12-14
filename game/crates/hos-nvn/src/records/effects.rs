//! Event and counter commands normally take effect at replay. HOS_COND_RECORD can
//! instead snapshot a condition or clear its report word during recording.

use super::{Record, pool, record, recording, replay::read_payload};
use crate::event::{ADD, hos_nvn_event_value};
use crate::{Read, Write};
use core::ffi::c_void;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

mod events;
mod queries;
mod waits;

const SIGNAL_EVENT: u32 = 4;
const REPORT_COUNTER: u32 = 5;
const CLEAR_BUF: u32 = 50;
const RENDER_COND: u32 = 42;
const COUNTER_WRITTEN: u64 = 1 << 32;
const SAMPLES_PASSED: u64 = 1;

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

/// # Safety
/// The caller checks the full, possibly unaligned 16-byte guest event.
/// It may overlap the command but not the recording slot or registers.
/// Growth makes room or terminates. The opcode is signal or wait.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_event(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    op: u32,
    event: *const u8,
    x: &[u64; 6],
    grow: pool::Grow,
) {
    let value = x[if op == SIGNAL_EVENT { 5 } else { 3 }] as u32;
    // SAFETY: diagnostics precede the charge, but the recorded GPU address
    // is the second word as it stands afterwards. No guest borrow escapes.
    unsafe {
        let dst = recording::hos_nvn_cmd_space(slot, size_of::<Record<Event>>(), cmd, grow);
        let gpu = event.add(8).cast::<u64>().read_unaligned();
        hos_nvn_event(&mut *dst.cast(), op, gpu, x[2] as u32, value);
    }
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

/// # Safety
/// Caller owns the slot and counters and lends the registers. Growth
/// makes room or terminates. Only reset, buffer clear and buffer copy
/// use this path. A reset never writes a guest counter at record time.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_transfer(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    op: u32,
    x: &[u64; 8],
    grow: pool::Grow,
) {
    const RESET_COUNTER: u32 = 37;
    // SAFETY: the reservation is disjoint from all register inputs.
    unsafe {
        if op == RESET_COUNTER {
            record(slot, cmd, grow, |dst| {
                dst.write(Record::new(op, [u64::from(x[1] as u32), 0]));
            });
        } else {
            record(slot, cmd, grow, |dst| hos_nvn_transfer(dst, op, x));
        }
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_transfer(dst: &mut MaybeUninit<Record<[u64; 3]>>, op: u32, x: &[u64; 8]) {
    // A clear ends with a 32-bit value and a zero pad. A copy ends with a 64-bit size.
    let last = if op == CLEAR_BUF { u64::from(x[3] as u32) } else { x[3] };
    dst.write(Record::new(op, [x[1], x[2], last]));
}

/// # Safety
/// The synchronous reader initializes the whole requested range on success.
/// Neither guest callback retains the scratch pointer. Keep forward chunk order
/// even for overlapping addresses and stop after the first failed operation.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_copy_cpu(src: u64, dst: u64, size: u64, read: Read, write: Write) {
    let mut buf = MaybeUninit::<[u8; 65536]>::uninit();
    let mut done = 0;
    while done < size {
        let n = (size - done).min(65536);
        // SAFETY: n fits the scratch space. A failed or partial read is never forwarded.
        if unsafe { read(src.wrapping_add(done), buf.as_mut_ptr().cast(), n) } == 0
            || unsafe { write(dst.wrapping_add(done), buf.as_ptr().cast(), n) } == 0
        {
            break;
        }
        done += n;
    }
}

/// # Safety
/// The synchronous guest writer reads only the provided bytes and retains
/// no pointer. A failed write stops this piece, not the rest of the clear.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_fill_cpu(dst: u64, size: u64, value: u32, phase: u32, write: Write) {
    let phase = (phase & 3) as usize;
    let mut words = [MaybeUninit::uninit(); 1025];
    let bytes = phase + size.min(4096) as usize;
    words[..bytes.div_ceil(4)].fill(MaybeUninit::new(value));
    let start = words.as_ptr().cast::<u8>().wrapping_add(phase);
    let mut done = 0;
    while done < size {
        let n = (size - done).min(4096);
        // SAFETY: the initialized prefix includes the phase and at most
        // 4096 more bytes. Each full chunk repeats the same four-byte phase.
        if unsafe { write(dst.wrapping_add(done), start.cast(), n) } == 0 {
            break;
        }
        done += n;
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ClearBuffer {
    dst: u64,
    size: u64,
    value: u32,
    pad: u32,
}

/// # Safety
/// The payload has min(len, 24) initialized bytes. Replay lends two disjoint
/// outputs for the command and its CPU mirror. Planning lends neither.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_clear_buffer(
    payload: *const u8,
    len: u32,
    out: Option<&mut MaybeUninit<ClearBuffer>>,
    words: Option<&mut [MaybeUninit<u32>; 64]>,
    cpu_max: u64,
) -> u32 {
    // SAFETY: the four integer fields include the producer's explicit zero pad.
    let c: ClearBuffer = unsafe { read_payload(payload, len) };
    if let Some(out) = out {
        out.write(c);
    }
    if c.size == 0 {
        return 0; // NVN_CLEAR_EMPTY
    }
    if c.size <= cpu_max
        && let Some(words) = words
    {
        let n = c.size.min(256).div_ceil(4) as usize;
        words[..n].fill(MaybeUninit::new(c.value));
        return 2; // NVN_CLEAR_MIRROR
    }
    1 // NVN_CLEAR_GPU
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
