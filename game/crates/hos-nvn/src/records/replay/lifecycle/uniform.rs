//! Inline uniform bytes belong to one renderer until the front of the queue
//! completes. A benchmark can also discard an appended tail. Only the replay
//! owner accesses this deque, never the background shader workers.

use super::Lifecycle;
use std::collections::VecDeque;

const PRUNE: u32 = 0;
const REWIND: u32 = 1;

struct Update {
    value: u64,
    dst: u64,
    bytes: Vec<u8>,
}

#[derive(Default)]
pub(super) struct History {
    rows: VecDeque<Update>,
}

#[repr(C)]
#[derive(Debug, PartialEq, Eq)]
struct Extent {
    count: usize,
    oldest: u64,
    lo: u64,
    hi: u64,
}

#[repr(C)]
struct Entry {
    dst: u64,
    data: *const u8,
    size: usize,
}

#[repr(C)]
#[derive(Debug, PartialEq, Eq)]
struct Search {
    lo: u64,
    hi: u64,
    index: usize,
}

const _: () = {
    assert!(size_of::<Extent>() == 32);
    assert!(size_of::<Entry>() == 24);
    assert!(size_of::<Search>() == 24);
};

impl History {
    fn append(&mut self, value: u64, dst: u64, data: &[u8]) -> bool {
        let mut bytes = Vec::new();
        if data.is_empty() || bytes.try_reserve_exact(data.len()).is_err() || self.rows.try_reserve(1).is_err() {
            return false;
        }
        bytes.extend_from_slice(data);
        self.rows.push_back(Update { value, dst, bytes });
        true
    }

    fn trim(&mut self, mode: u32, arg: u64) -> Extent {
        match mode {
            PRUNE => {
                while self.rows.front().is_some_and(|row| row.value <= arg) {
                    self.rows.pop_front();
                }
            }
            REWIND => self.rows.truncate(arg as usize),
            _ => {}
        }
        let mut lo = u64::MAX;
        let mut hi = 0;
        for row in &self.rows {
            // The broad rejection envelope saturates even at the address limit.
            lo = lo.min(row.dst);
            hi = hi.max(row.dst.saturating_add(row.bytes.len() as u64));
        }
        let oldest = self.rows.front().map_or(u64::MAX, |row| row.value);
        Extent { count: self.rows.len(), oldest, lo, hi }
    }

    fn search(&self, first: usize, lim: usize, addr: u64, n: u64) -> Search {
        const RETRY: Search = Search { lo: 0, hi: 0, index: usize::MAX };
        if first > lim || lim > self.rows.len() || n == 0 {
            return RETRY;
        }
        let Some(stop) = addr.checked_add(n) else { return RETRY };
        let mut lo = 0;
        let mut hi = u64::MAX;
        for (i, row) in self.rows.range(first..lim).enumerate() {
            // Per-write bounds follow the replay's unsigned address arithmetic.
            let end = row.dst.wrapping_add(row.bytes.len() as u64);
            if row.dst < stop && addr < end {
                return Search { lo: 0, hi: 0, index: first + i };
            }
            if end <= addr {
                lo = lo.max(end);
            }
            if row.dst >= stop {
                hi = hi.min(row.dst);
            }
        }
        Search { lo, hi, index: lim }
    }
}

/// # Safety
/// The renderer lends an exclusive lifecycle handle and a separate initialized
/// command payload for this call. No recording pointer is retained.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_lifecycle_ub_append(
    state: &mut Lifecycle,
    value: u64,
    dst: u64,
    data: *const u8,
    size: u32,
) -> i32 {
    if data.is_null() || size == 0 {
        return 0;
    }
    // SAFETY: size is the validated inline byte count on the 64-bit host.
    let bytes = unsafe { std::slice::from_raw_parts(data, size as usize) };
    i32::from(state.uniforms.append(value, dst, bytes))
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_lifecycle_ub_trim(state: &mut Lifecycle, mode: u32, arg: u64) -> Extent {
    state.uniforms.trim(mode, arg)
}

// The caller reads these bytes during flush under replay_mu. The pointer is
// borrowed until the next mutation of this renderer's history, at the latest.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_lifecycle_ub_entry(state: &Lifecycle, index: usize) -> Entry {
    match state.uniforms.rows.get(index) {
        Some(row) => Entry { dst: row.dst, data: row.bytes.as_ptr(), size: row.bytes.len() },
        None => Entry { dst: 0, data: std::ptr::null(), size: 0 },
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_lifecycle_ub_search(state: &Lifecycle, first: usize, lim: usize, addr: u64, n: u64) -> Search {
    state.uniforms.search(first, lim, addr, n)
}

/// # Safety
/// The renderer lends a separate writable buffer of n bytes. Only overlapping
/// bytes are written. No application memory or callback is retained.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_lifecycle_ub_apply(
    state: &Lifecycle,
    begin: usize,
    lim: usize,
    addr: u64,
    dst: *mut u8,
    n: u64,
) {
    let rows = &state.uniforms.rows;
    if begin >= lim || lim > rows.len() || dst.is_null() {
        return;
    }
    let Some(stop) = addr.checked_add(n) else { return };
    for row in rows.range(begin..lim) {
        let lo = addr.max(row.dst);
        let hi = stop.min(row.dst.wrapping_add(row.bytes.len() as u64));
        if lo < hi {
            // SAFETY: the intersection fits both disjoint buffers. Copying in
            // stream order keeps the last write to each byte.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    row.bytes.as_ptr().add((lo - row.dst) as usize),
                    dst.add((lo - addr) as usize),
                    (hi - lo) as usize,
                );
            }
        }
    }
}

#[test]
fn prune_only_a_completed_prefix_and_rewind_only_the_tail() {
    let mut history = History::default();
    let empty = Extent { count: 0, oldest: u64::MAX, lo: u64::MAX, hi: 0 };
    assert_eq!(history.trim(PRUNE, 1), empty);
    assert!(!history.append(0, 0, &[]));
    assert!(history.append(7, 12, &[1, 2]));
    assert!(history.append(13, 30, &[3]));
    assert!(history.append(9, u64::MAX - 1, &[4, 5, 6]));
    // Later timestamps need not be sorted after queues resume.
    let pending = Extent { count: 2, oldest: 13, lo: 30, hi: u64::MAX };
    assert_eq!(history.trim(PRUNE, 10), pending);
    assert_eq!(history.trim(REWIND, u64::MAX), pending);
    assert_eq!(history.trim(9, 0), pending);
    assert_eq!(history.trim(REWIND, 1), Extent { count: 1, oldest: 13, lo: 30, hi: 31 });
    assert_eq!(history.trim(PRUNE, 13), empty);
}

#[test]
fn restricted_gaps_distinguish_covered_ranges_from_invalid_spans() {
    let mut history = History::default();
    assert!(history.append(1, 100, &[1, 2]));
    assert!(history.append(2, 60, &[1, 2]));
    assert!(history.append(3, 10, &[3, 4, 5]));
    assert!(history.append(4, 35, &[6]));
    assert_eq!(history.search(0, 3, 13, 47), Search { lo: 13, hi: 60, index: 3 });
    assert_eq!(history.search(1, 4, 13, 47).index, 3);
    assert_eq!(history.search(0, 4, 12, 49).index, 1);
    assert_eq!(history.search(1, 1, 100, 1), Search { lo: 0, hi: u64::MAX, index: 1 });
    for (first, lim, addr, n) in [(2, 1, 0, 1), (0, 5, 0, 1), (0, 1, 10, 0), (0, 4, u64::MAX, 1)] {
        assert_eq!(history.search(first, lim, addr, n).index, usize::MAX);
    }
    assert!(history.append(5, u64::MAX - 1, &[4, 5, 6]));
    assert_eq!(history.search(4, 5, 2, 1), Search { lo: 1, hi: u64::MAX - 1, index: 5 });
}

#[test]
#[allow(unsafe_code)]
fn update_bytes_outlive_the_recording_and_overlap_in_stream_order() {
    let mut owner = Lifecycle::default();
    let mut source = [1, 2, 3, 4];
    // SAFETY: source bytes live through the append only. The rejected null
    // and empty inputs require no valid span.
    unsafe {
        assert_eq!(hos_nvn_lifecycle_ub_append(&mut owner, 1, 10, std::ptr::null(), 4), 0);
        assert_eq!(hos_nvn_lifecycle_ub_append(&mut owner, 1, 10, source.as_ptr(), 0), 0);
        assert_eq!(hos_nvn_lifecycle_ub_append(&mut owner, 1, 10, source.as_ptr(), 4), 1);
    }
    source.fill(0);
    assert!(owner.uniforms.append(2, 12, &[9, 8, 7]));
    let entry = hos_nvn_lifecycle_ub_entry(&owner, 0);
    assert_eq!((entry.dst, entry.size), (10, 4));
    assert_ne!(entry.data, source.as_ptr());
    assert!(hos_nvn_lifecycle_ub_entry(&owner, 2).data.is_null());
    let mut out = [0xaa; 6];
    // SAFETY: the four destination bytes are writable, separate from the owner.
    unsafe { hos_nvn_lifecycle_ub_apply(&owner, 0, 2, 11, out.as_mut_ptr().add(1), 4) };
    assert_eq!(out, [0xaa, 2, 9, 8, 7, 0xaa]);
}
