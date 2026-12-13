//! Exact counts of program serials held by recordings and submission copies.

use super::HASH;
use core::ffi::c_void;
use core::slice;
use core::sync::atomic::{AtomicU64, Ordering};

/// # Safety
/// The caller holds the slot's read lock over a nonempty array of count serials.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_prog_listed(serials: *const u64, count: u32, serial: u64) -> i32 {
    // SAFETY: the lock prevents growth and reuse until this call returns.
    let list = unsafe { slice::from_raw_parts(serials, count as usize) };
    i32::from(list.contains(&serial))
}

/// # Safety
/// One writer owns this slot's 64-word filter, initially null. The callback
/// publishes the serial under the slot lock and returns the current filter,
/// possibly replacing the old allocation. History is an aligned atomic word.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_prog_track(
    slot: *mut c_void,
    serial: u64,
    filter: *const u64,
    history: *mut u64,
    append: extern "C" fn(*mut c_void, u64) -> *mut u64,
) {
    let index = (serial.wrapping_mul(HASH) >> 58) as usize;
    // SAFETY: the top six bits select a filter word. Never use this pointer after append.
    if !filter.is_null() && unsafe { filter.add(index).read() } == serial {
        return;
    }
    let current = append(slot, serial);
    // SAFETY: only the writer touches the new filter. Readers use the separate list.
    unsafe { current.add(index).write(serial) };
    // SAFETY: the host reads this same word atomically with acquire ordering.
    let seen = unsafe { AtomicU64::from_ptr(history) };
    let mut previous = seen.load(Ordering::Relaxed);
    while previous < serial {
        match seen.compare_exchange_weak(previous, serial, Ordering::Release, Ordering::Relaxed) {
            Ok(_) => break,
            Err(value) => previous = value,
        }
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Entry {
    serial: u64,
    count: i32,
}

const _: () = assert!(size_of::<Entry>() == 16 && core::mem::offset_of!(Entry, count) == 8);

fn home(serial: u64, mask: usize) -> usize {
    (serial.wrapping_mul(HASH) >> 32) as usize & mask
}

// The table is at most half full. The first empty slot also answers an unsuccessful lookup.
fn position(table: &[Entry], serial: u64) -> usize {
    let mask = table.len() - 1;
    let mut i = home(serial, mask);
    while table[i].serial != 0 && table[i].serial != serial {
        i = (i + 1) & mask;
    }
    i
}

fn erase(table: &mut [Entry], mut gap: usize) {
    let mask = table.len() - 1;
    let mut next = (gap + 1) & mask;
    while table[next].serial != 0 {
        let start = home(table[next].serial, mask);
        // Move only entries whose original probe passed through the gap, including wraparound.
        if (gap.wrapping_sub(start) & mask) < (next.wrapping_sub(start) & mask) {
            table[gap] = table[next];
            gap = next;
        }
        next = (next + 1) & mask;
    }
    table[gap] = Entry::default();
}

fn rehash(old: &[Entry], new: &mut [Entry]) {
    for &entry in old {
        if entry.serial != 0 {
            new[position(new, entry.serial)] = entry;
        }
    }
}

// Return the consumed prefix so the host can grow through its retrying allocator
// without releasing prog_lock. A decrement of an absent serial changes nothing.
fn adjust(table: &mut [Entry], used: &mut usize, serials: &[u64], delta: i32) -> usize {
    for (n, &serial) in serials.iter().enumerate() {
        if serial == 0 {
            continue;
        }
        if table.is_empty() {
            if delta > 0 {
                return n;
            }
            continue;
        }
        let i = position(table, serial);
        if table[i].serial == 0 {
            if delta <= 0 {
                continue;
            }
            if *used == table.len() / 2 {
                return n;
            }
            table[i] = Entry { serial, count: delta };
            *used += 1;
        } else if let Some(count) = table[i].count.checked_add(delta) {
            if count > 0 {
                table[i].count = count;
            } else {
                erase(table, i);
                *used -= 1;
            }
        } else {
            return usize::MAX;
        }
    }
    serials.len()
}

/// # Safety
/// The caller holds at least a read lock on a populated power-of-two table.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_prog_find(table: *const Entry, cap: usize, serial: u64) -> usize {
    // SAFETY: the lock prevents replacement for this call.
    let table = unsafe { slice::from_raw_parts(table, cap) };
    let i = position(table, serial);
    if table[i].serial == serial { i } else { cap }
}

/// # Safety
/// Under the exclusive lock, old has cap entries and new is an independent,
/// zeroed allocation of twice that many entries.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_prog_rehash(old: *const Entry, cap: usize, new: *mut Entry) {
    // SAFETY: the allocator owns both disjoint spans until the rehash finishes.
    unsafe { rehash(slice::from_raw_parts(old, cap), slice::from_raw_parts_mut(new, cap * 2)) }
}

/// # Safety
/// The caller holds the exclusive lock on the table and used count, passes
/// independent readable serials (n > 0), and a delta of +1 or -1.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_prog_adjust(
    table: *mut Entry,
    cap: usize,
    used: &mut usize,
    serials: *const u64,
    n: usize,
    delta: i32,
) -> usize {
    // SAFETY: the initial null table has zero capacity. All other spans are checked by the host.
    let table = if cap == 0 { &mut [] } else { unsafe { slice::from_raw_parts_mut(table, cap) } };
    // SAFETY: the host retains the source recording or retirement list throughout.
    adjust(table, used, unsafe { slice::from_raw_parts(serials, n) }, delta)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn growth_and_wrapped_deletion_keep_full_serials_distinct() {
        let mut table = vec![Entry::default(); 8];
        let mut used = 0;
        let mut expected = BTreeMap::new();
        // Make the first cluster wrap around slot zero, then force multiple growths.
        let mut keys: Vec<u64> = (1..).filter(|&s| home(s, 7) == 7).take(4).collect();
        keys.extend((0..1500).map(|i| (i << 16) | 13));
        keys.extend([0, 13, 13, u64::MAX]);
        for (batch, delta) in [(&keys[..4], 1), (&keys[..1], -1), (&keys[4..], 1), (&keys[..], -1), (&keys[..], -1)] {
            let mut rest = batch;
            while !rest.is_empty() {
                let done = adjust(&mut table, &mut used, rest, delta);
                rest = &rest[done..];
                if !rest.is_empty() {
                    let mut larger = vec![Entry::default(); table.len() * 2];
                    rehash(&table, &mut larger);
                    table = larger;
                }
            }
            for &key in batch {
                if key != 0 {
                    let count = expected.entry(key).or_insert(0);
                    *count += delta;
                    if *count <= 0 {
                        expected.remove(&key);
                    }
                }
            }
            assert_eq!(used, expected.len());
            for (&key, &count) in &expected {
                let entry = table[position(&table, key)];
                assert_eq!((entry.serial, entry.count), (key, count));
            }
        }
        assert_eq!(used, 0);
    }
}
