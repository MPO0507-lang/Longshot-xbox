//! Samples-passed reports. The renderer owns the ring, the report slots and
//! their submission lifetimes. An uncertain count must leave the slot visible.

use crate::Read;
use crate::records::HASH;

const POOL: u64 = 65536;
const BUFFER: u64 = 8192;

/// Replay calls this before each command buffer. The last scan included
/// every open run, so any newly queued run either started at or after that
/// scan's next query, or was already covered by its lower bound. Retiring
/// reports can only raise the true tail. Rescan before denying space.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_query_room(
    bounds: &mut [u64; 2],
    next: u64,
    oldest_open: u64,
    oldest_queued: extern "C" fn() -> u64,
) -> i32 {
    let [floor, previous] = bounds;
    let rewound = next < core::mem::replace(previous, next);
    *floor = (*floor).min(oldest_open);
    if !rewound && next - *floor <= POOL - BUFFER {
        return 1;
    }
    *floor = next.min(oldest_open).min(oldest_queued());
    i32::from((next - *floor).wrapping_add(BUFFER) <= POOL)
}

#[repr(C)]
struct Slot {
    addr: u64,
    seq: u64,
}

const _: () = assert!(size_of::<Slot>() == 16);
type Slots = [Slot; 1 << 14];

fn index(addr: u64) -> usize {
    ((addr >> 4).wrapping_mul(HASH) >> 50) as usize
}

/// Each report advances the sequence, including those with no queries.
/// The replay thread lends its entire table and separate counter exclusively.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_report_next(slots: &mut Slots, seq: &mut u64, addr: u64) -> u64 {
    *seq = seq.wrapping_add(1);
    slots[index(addr)] = Slot { addr, seq: *seq };
    *seq
}

/// # Safety
/// The synchronous guest reader may write at most eight bytes. It retains
/// no pointer and cannot reenter replay or mutate the borrowed slot table.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_report_current(slots: &Slots, addr: u64, seq: u64, ts: u64, read: Read) -> i32 {
    let slot = &slots[index(addr)];
    if slot.addr != addr || slot.seq != seq {
        return 0;
    }
    let mut now = 0u64;
    // SAFETY: the initialized word also preserves zeroes on a partial read.
    unsafe { read(addr.wrapping_add(8), (&raw mut now).cast(), 8) };
    i32::from(now == ts)
}

/// Snapshot the coherent query ring. A copy is ready only after both words arrive.
///
/// # Safety
/// The renderer owns the device mapping of 65536 aligned pairs for this call.
/// It supplies count disjoint, initialized scratch pairs for exclusive access.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_query_copy(pairs: *mut u64, ring: *const u64, first: u64, count: usize) {
    if count == 0 {
        return;
    }
    // SAFETY: only the collector's private memory is borrowed.
    let pairs = unsafe { core::slice::from_raw_parts_mut(pairs.cast::<[u64; 2]>(), count) };
    for (i, dst) in pairs.iter_mut().enumerate() {
        let at = first.wrapping_add(i as u64) as u16;
        let src = ring.wrapping_add(2 * usize::from(at));
        // SAFETY: the ring index is 16 bits. Poll availability before count.
        let (available, samples) = unsafe { (src.wrapping_add(1).read_volatile(), src.read_volatile()) };
        *dst = [samples, u64::from(available != 0 && samples != u64::MAX)];
    }
}

/// # Safety
/// The renderer lends count contiguous aligned mapped pairs at initialization
/// or after completion. No submission can access these slots during reset.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_query_clear(pairs: *mut u64, count: usize) {
    for i in 0..count {
        let dst = pairs.wrapping_add(2 * i);
        // SAFETY: the caller splits the cleared range at ring wrap.
        unsafe {
            dst.write_volatile(u64::MAX);
            dst.wrapping_add(1).write_volatile(0);
        }
    }
}

/// Store one report's count and availability in its first query pair.
/// A missing query keeps the report visible, even when the other draws sum to zero.
///
/// # Safety
/// The collector lends count initialized, aligned pairs from its private
/// scratch buffer. No device or other report can access them during reduction.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_query_sum(pairs: *mut u64, count: usize) -> i32 {
    if count == 0 {
        return 1;
    }
    // SAFETY: the two-word pairs are contiguous and exclusively owned.
    let pairs = unsafe { core::slice::from_raw_parts_mut(pairs.cast::<[u64; 2]>(), count) };
    let mut total = 0u64;
    for &[samples, available] in pairs.iter() {
        if available == 0 {
            pairs[0][1] = 0;
            return 0;
        }
        total = total.wrapping_add(samples);
    }
    pairs[0][0] = total;
    1
}
