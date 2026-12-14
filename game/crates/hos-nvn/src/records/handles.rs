//! Only EndRecording can publish a live handle. Treat handle values as opaque
//! integers. A miss without copy_lock must be retried under that lock by the host.

use super::HASH;
use core::slice;
use core::sync::atomic::{AtomicU64, Ordering};

const _: () = assert!(size_of::<AtomicU64>() == 8 && align_of::<AtomicU64>() == 8);

fn home(handle: u64, mask: usize) -> usize {
    (handle.wrapping_mul(HASH) >> 24) as usize & mask
}

// The writer keeps the table at most half full. Bound the reader too, since
// removal can move an entry behind it while it is walking the cluster.
fn probe(slots: &[AtomicU64], handle: u64, order: Ordering) -> Option<(usize, bool)> {
    let mask = slots.len() - 1;
    let mut i = home(handle, mask);
    for _ in 0..slots.len() {
        let value = slots[i].load(order);
        if value == handle || value == 0 {
            return Some((i, value == handle));
        }
        i = (i + 1) & mask;
    }
    None
}

pub(super) fn insert(slots: &[AtomicU64], handle: u64, order: Ordering) -> bool {
    // Both paths hold the exclusive writer lock. Check the common vacant
    // slot first and store there without testing the handle twice.
    let mask = slots.len() - 1;
    let mut i = home(handle, mask);
    for _ in 0..slots.len() {
        let value = slots[i].load(Ordering::Relaxed);
        if value == 0 {
            slots[i].store(handle, order);
            return true;
        }
        if value == handle {
            break;
        }
        i = (i + 1) & mask;
    }
    false
}

pub(super) fn remove(slots: &[AtomicU64], handle: u64) -> bool {
    let Some((mut gap, true)) = probe(slots, handle, Ordering::Relaxed) else { return false };
    let mask = slots.len() - 1;
    slots[gap].store(0, Ordering::Release);
    let mut next = (gap + 1) & mask;
    loop {
        let value = slots[next].load(Ordering::Relaxed);
        if value == 0 {
            return true;
        }
        let start = home(value, mask);
        if (next.wrapping_sub(start) & mask) >= (next.wrapping_sub(gap) & mask) {
            // Publish the replacement before clearing the old slot. A concurrent
            // reader may see the same value twice, or miss and retry with the lock.
            slots[gap].store(value, Ordering::Release);
            slots[next].store(0, Ordering::Release);
            gap = next;
        }
        next = (next + 1) & mask;
    }
}

/// # Safety
/// The writer holds copy_lock. Both tables are aligned, independent allocations.
/// The old table contains cap slots. The new one contains twice as many zeroes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_handles_rehash(old: *const AtomicU64, cap: usize, new: *const AtomicU64) {
    // SAFETY: the previous publication remains readable, even after growth.
    let old = unsafe { slice::from_raw_parts(old, cap) };
    // SAFETY: the new table has been allocated but has no concurrent readers yet.
    let new = unsafe { slice::from_raw_parts(new, cap * 2) };
    for slot in old {
        let handle = slot.load(Ordering::Relaxed);
        if handle != 0 {
            // The host publishes the completed table with one release store.
            insert(new, handle, Ordering::Relaxed);
        }
    }
}

/// # Safety
/// Under exclusive copy_lock the host supplies a nonzero handle and a live,
/// aligned power-of-two table of cap slots, at most half full.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_handles_add(slots: *const AtomicU64, cap: usize, handle: u64) -> i32 {
    // SAFETY: only this thread mutates the published slots. Readers use atomic loads.
    i32::from(insert(unsafe { slice::from_raw_parts(slots, cap) }, handle, Ordering::Release))
}

/// # Safety
/// The pointer and capacity come from one immutable publication or the locked
/// table. The host retains all published allocations. The handle is nonzero.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_handles_has(slots: *const AtomicU64, cap: usize, handle: u64) -> i32 {
    // SAFETY: neither growth nor retirement invalidates the slot storage.
    let slots = unsafe { slice::from_raw_parts(slots, cap) };
    i32::from(matches!(probe(slots, handle, Ordering::Acquire), Some((_, true))))
}

/// A lock-free miss can race a backward shift or a new publication. Retry
/// that miss under the host's read lock, then check the recording's tag.
/// Never derive a pointer from an unrecognized guest value.
///
/// # Safety
/// The published table is retained as for hos_nvn_handles_has, or absent
/// when cap is zero. Only host copies can be members. A hit from either
/// probe guarantees its prefix remains allocated through the tag read.
/// The retry must release its lock and return normally.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_check_handle(
    slots: *const AtomicU64,
    cap: usize,
    handle: u64,
    retry: extern "C" fn(u64) -> i32,
) -> i32 {
    // SAFETY: slots and capacity belong to the same immutable publication.
    let seen = handle != 0 && cap != 0 && unsafe { hos_nvn_handles_has(slots, cap, handle) } != 0;
    if !seen && retry(handle) == 0 {
        return 0;
    }
    // SAFETY: either probe established membership before accessing the prefix.
    i32::from(unsafe { super::recording::copy_is_live(handle) })
}

/// # Safety
/// As for add, the host holds exclusive copy_lock over the current table.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_handles_remove(slots: *const AtomicU64, cap: usize, handle: u64) -> i32 {
    // SAFETY: no concurrent writer can change the probe sequence.
    i32::from(remove(unsafe { slice::from_raw_parts(slots, cap) }, handle))
}
