//! A virtual pool is smaller than 1 TiB and uses 64 KiB pages. Each run
//! therefore fits in 24 bits. Pack it with the physical page's 40-bit guest
//! address so a reader always observes an address and length from one update.

use super::{Pool, PoolHost, Range, VIRTUAL, hos_nvn_pool_end, hos_nvn_pool_live};
use core::cell::Cell;
use core::ffi::c_void;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::RwLock;

pub(super) const PAGE: u64 = 1 << 16;
const ADDRESS_BITS: u32 = 40;
pub(super) const BASE: u64 = 1 << ADDRESS_BITS;
const ADDRESS: u64 = BASE - 1;

struct Mapping {
    gpu: u64,
    end: u64,
    pages: Box<[AtomicU64]>,
    retired: AtomicBool,
}

impl Mapping {
    fn page(&self, gpu: u64) -> Option<&AtomicU64> {
        // Addresses below this base wrap to an index beyond the table.
        // Checking the slice also proves the selected page is in range.
        let index = (gpu.wrapping_sub(self.gpu) / PAGE) as usize;
        let page = self.pages.get(index)?;
        (!self.retired.load(Ordering::Acquire)).then_some(page)
    }
}

// GPU ranges are assigned in order and never reused. Keep retired tables as
// long as the process, just like dead_vmaps, so cached references stay valid.
static MAPS: RwLock<Vec<&'static Mapping>> = RwLock::new(Vec::new());
thread_local! {
    static RECENT: Cell<[Option<&'static Mapping>; 2]> = const { Cell::new([None; 2]) };
    #[cfg(test)]
    static SEARCHES: Cell<usize> = const { Cell::new(0) };
}

#[inline]
fn lookup(gpu: u64) -> Option<(&'static Mapping, &'static AtomicU64)> {
    let cached = RECENT.get();
    for map in cached.into_iter().flatten() {
        if let Some(page) = map.page(gpu) {
            return Some((map, page));
        }
    }
    let map = search(gpu)?;
    let page = map.page(gpu)?;
    RECENT.set([Some(map), cached[0]]);
    Some((map, page))
}

fn search(gpu: u64) -> Option<&'static Mapping> {
    #[cfg(test)]
    SEARCHES.set(SEARCHES.get() + 1);
    let maps = MAPS.read().unwrap_or_else(|e| e.into_inner());
    let i = maps.partition_point(|m| m.end <= gpu);
    maps.get(i).copied()
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_map_create(size: u64) -> u64 {
    if size == 0 || size >= BASE || !size.is_multiple_of(PAGE) {
        return 0;
    }
    let pages = Box::<[AtomicU64]>::new_zeroed_slice((size / PAGE) as usize);
    // SAFETY: an all-zero AtomicU64 is a valid, initially unmapped page.
    let pages = unsafe { pages.assume_init() };
    let mut maps = MAPS.write().unwrap_or_else(|e| e.into_inner());
    let gpu = maps.last().map_or(BASE, |m| m.end);
    let Some(end) = gpu.checked_add(size) else { return 0 };
    maps.push(Box::leak(Box::new(Mapping { gpu, end, pages, retired: AtomicBool::new(false) })));
    gpu
}

/// A borrowed view for the host's remap and readback callbacks. Never
/// expose a table for an interior address supplied as a pool's base.
#[derive(Default)]
#[repr(C)]
struct MapView {
    gpu: u64,
    size: u64,
    page: *const AtomicU64,
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_map_find(gpu: u64) -> MapView {
    match lookup(gpu) {
        Some((m, _)) if m.gpu == gpu => MapView { gpu, size: m.end - gpu, page: m.pages.as_ptr() },
        _ => MapView::default(),
    }
}

/// # Safety
/// The host supplies a checked pool. Only a virtual pool's GPU address is read.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_pool_view(pool: *const Pool) -> MapView {
    // SAFETY: a virtual pool stores its address, never its page table.
    let gpu = unsafe {
        if (*pool).flags & VIRTUAL == 0 {
            return MapView::default();
        }
        (*pool).gpu
    };
    if gpu < BASE { MapView::default() } else { hos_nvn_map_find(gpu) }
}

#[repr(i32)]
enum PoolRelease {
    Stale = 0,
    Finished = 1,
    Retire = 2,
    Notify = 3,
}

/// Untrack a physical pool once. A virtual pool stays live until the host
/// notifies replay, retires the table under its lock and clears the tag.
///
/// # Safety
/// The host owns the pool and supplies disjoint output storage. A live pool
/// has initialized fields. Retained page tables outlive the returned view.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_pool_release(
    pool: *mut Pool,
    host: &PoolHost,
    out: &mut MaybeUninit<MapView>,
) -> PoolRelease {
    // SAFETY: check the tag before touching any other guest fields.
    if unsafe { hos_nvn_pool_live(pool, 0) } == 0 {
        return PoolRelease::Stale;
    }
    // SAFETY: a live pool supplies a readable flag and GPU address.
    let map = unsafe { hos_nvn_pool_view(pool) };
    if map.page.is_null() {
        // SAFETY: publish removal while the tag is still live.
        unsafe { hos_nvn_pool_end(pool, Some(host)) };
        return PoolRelease::Finished;
    }
    // SAFETY: the view describes every page of the retained table.
    let mapped = unsafe { hos_nvn_mapped(map.page, map.size) };
    out.write(map);
    if mapped != 0 { PoolRelease::Notify } else { PoolRelease::Retire }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_map_retire(gpu: u64) {
    if let Some((m, _)) = lookup(gpu).filter(|(m, _)| m.gpu == gpu) {
        m.retired.store(true, Ordering::Release);
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_virtual_span(gpu: u64) -> Range {
    let Some((_, page)) = lookup(gpu) else { return Range { address: 0, size: 0 } };
    hos_nvn_page(page, gpu % PAGE)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_virtual_address(gpu: u64) -> u64 {
    hos_nvn_virtual_span(gpu).address
}

/// Four words read from each 40-byte request. The storage-class tail is ignored.
#[repr(C)]
struct Request {
    pool: u64,
    physical: i64,
    offset: i64,
    size: u64,
}

impl Request {
    fn valid(&self, capacity: u64) -> bool {
        self.offset >= 0
            && self.physical >= 0
            && self.size != 0
            && self.size <= capacity
            && self.offset as u64 <= capacity - self.size
            && (self.offset as u64 | self.physical as u64 | self.size).is_multiple_of(PAGE)
    }
}

#[repr(C)]
struct MapChange {
    request: Request,
    storage: *const Pool,
    physical: u64,
}

#[repr(i32)]
enum MapResult {
    Ready = 0,
    Notify = 1,
    InvalidRequest = 2,
    MissingPool = 3,
    UnalignedPool = 4,
    InvalidPhysical = 5,
}

const _: () = {
    assert!(size_of::<MapView>() == 24 && size_of::<Guest>() == 24);
    assert!(size_of::<Request>() == 32);
    assert!(size_of::<MapChange>() == 48 && core::mem::offset_of!(MapChange, physical) == 40);
    assert!(size_of::<AtomicU64>() == 8 && align_of::<AtomicU64>() == 8);
};

/// # Safety
/// Caller checks the entire request array and provides space for the result.
/// Return the decoded fields even on failure for the host's diagnostic.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_map_request(src: *const Request, capacity: u64, out: *mut Request) -> i32 {
    // SAFETY: the four words need not be aligned. All bit patterns are valid.
    let r = unsafe { src.read_unaligned() };
    let valid = r.valid(capacity);
    // SAFETY: the output is a checked host local.
    unsafe { out.write(r) };
    i32::from(valid)
}

/// # Safety
/// Caller supplies a readable physical pool and has validated the request.
/// The host still checks the returned span against its actual guest window.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_map_physical(pool: *const Pool, offset: u64, size: u64) -> u64 {
    // SAFETY: copy the fields used for validation and use that same base for publication.
    let (memory, gpu, capacity) = unsafe { ((*pool).memory, (*pool).gpu, (*pool).size) };
    if memory == 0 || memory != gpu || size > capacity || offset > capacity - size {
        return 0;
    }
    memory.checked_add(offset).filter(|&p| p < BASE && size <= BASE - p).unwrap_or(0)
}

/// Prepare exactly one request. The host notifies replay before taking its
/// write lock, then publishes this change before decoding the next request.
/// A later rejection leaves all earlier publications visible.
///
/// # Safety
/// The host supplies a retained page table and a checked array containing
/// entry `index`. The non-throwing guest translator returns a readable pool
/// or null. No guest borrow survives notification or remapping.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_map_prepare(
    map: &MapView,
    requests: *const u8,
    index: u32,
    guest: extern "C" fn(u64, u64) -> *mut c_void,
    out: &mut MaybeUninit<MapChange>,
) -> MapResult {
    // SAFETY: the host checked all 40 bytes. Only the prefix is initialized,
    // and it may start at an odd address.
    let request = unsafe { requests.add(index as usize * 40).cast::<Request>().read_unaligned() };
    let change = out.write(MapChange { request, storage: core::ptr::null(), physical: 0 });
    let r = &change.request;
    if !r.valid(map.size) {
        return MapResult::InvalidRequest;
    }
    if r.pool != 0 {
        let pool = guest(r.pool, size_of::<Pool>() as u64).cast::<Pool>();
        if pool.is_null() {
            return MapResult::MissingPool;
        }
        if !pool.is_aligned() {
            return MapResult::UnalignedPool;
        }
        // SAFETY: the pool is in the guest window and suitably aligned.
        let address = unsafe { hos_nvn_map_physical(pool, r.physical as u64, r.size) };
        if address == 0 || guest(address, r.size).is_null() {
            return MapResult::InvalidPhysical;
        }
        change.storage = pool;
        change.physical = address;
    }
    // SAFETY: the entire page-aligned subrange fits this retained table.
    let mapped = unsafe { hos_nvn_mapped(map.page.add((r.offset as u64 / PAGE) as usize), r.size) };
    if mapped != 0 { MapResult::Notify } else { MapResult::Ready }
}

fn entry(address: u64, next: u64) -> u64 {
    if address == 0 {
        return 0;
    }
    let following = if next & ADDRESS == address + PAGE { next >> ADDRESS_BITS } else { 0 };
    address | ((following + 1) << ADDRESS_BITS)
}

// A run depends only on this page and its successor. Repair the changed
// interval backwards, stopping at the first unaffected predecessor.
fn update(pages: &[AtomicU64], first: usize, end: usize, base: u64) -> usize {
    let mut next = pages.get(end).map_or(0, |p| p.load(Ordering::Relaxed));
    for i in (0..end).rev() {
        let old = pages[i].load(Ordering::Relaxed);
        let address = if i < first {
            old & ADDRESS
        } else if base == 0 {
            0
        } else {
            base + (i - first) as u64 * PAGE
        };
        next = entry(address, next);
        if next != old {
            pages[i].store(next, Ordering::Release);
        } else if i < first {
            return end - i;
        }
    }
    end
}

/// # Safety
/// The caller holds the map's exclusive lock, supplies a validated page
/// range and keeps its aligned table live for all concurrent readers.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_remap(table: *const AtomicU64, capacity: u64, offset: u64, size: u64, base: u64) {
    // SAFETY: each pool owns capacity / PAGE aligned, initially zero words.
    let pages = unsafe { core::slice::from_raw_parts(table, (capacity / PAGE) as usize) };
    update(pages, (offset / PAGE) as usize, ((offset + size) / PAGE) as usize, base);
}

/// # Safety
/// Caller supplies a checked subrange of a live or retained map.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_mapped(start: *const AtomicU64, size: u64) -> i32 {
    // SAFETY: page storage remains allocated even after retirement.
    let pages = unsafe { core::slice::from_raw_parts(start, (size / PAGE) as usize) };
    i32::from(pages.iter().any(|p| p.load(Ordering::Acquire) != 0))
}

fn hos_nvn_page(page: &AtomicU64, within: u64) -> Range {
    let value = page.load(Ordering::Acquire);
    if value == 0 {
        return Range { address: 0, size: 0 };
    }
    Range { address: (value & ADDRESS) + within, size: (value >> ADDRESS_BITS) * PAGE - within }
}

/// # Safety
/// The caller holds the map read lock for this entire operation, checks the
/// identity floor and supplies n writable bytes. Each copy must check guest
/// page ownership before and after the platform's non-faulting read.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_snapshot(
    mut gpu: u64,
    mut dst: *mut u8,
    mut n: u64,
    copy: unsafe extern "C" fn(u64, *mut u8, u64) -> i32,
) -> i32 {
    while n != 0 {
        // The host checks a physical range as one piece, including its end.
        let span = if gpu < BASE { Range { address: gpu, size: n } } else { hos_nvn_virtual_span(gpu) };
        let chunk = span.size.min(n);
        // SAFETY: the checked destination covers the remaining length, and
        // the host rejects unreadable or returned source pages.
        if span.address == 0 || unsafe { copy(span.address, dst, chunk) } == 0 {
            return 0;
        }
        dst = dst.wrapping_add(chunk as usize);
        gpu += chunk;
        n -= chunk;
    }
    1
}

/// The host keeps retired tables allocated. A lookup borrows one entry,
/// never the guest memory to which the entry resolves.
#[repr(C)]
struct Guest {
    base: *mut u8,
    end: u64,
    written: extern "C" fn(*mut u8, usize),
}

impl Guest {
    fn span(&self, gpu: u64) -> Option<Range> {
        const SYSTEM_BASE: u64 = 0x1000000;
        if gpu < BASE {
            return (SYSTEM_BASE..self.end).contains(&gpu).then(|| Range { address: gpu, size: self.end - gpu });
        }
        let result = hos_nvn_virtual_span(gpu);
        (result.address != 0 && result.address < self.end && result.size <= self.end - result.address).then_some(result)
    }

    /// # Safety
    /// The caller provides a readable (write) or writable (read) buffer of
    /// length n and owns the corresponding access to the guest window.
    #[allow(unsafe_code)]
    unsafe fn transfer<const WRITE: bool>(&self, mut gpu: u64, mut bytes: *mut u8, mut n: u64) -> i32 {
        if n > isize::MAX as u64 || (n != 0 && bytes.is_null()) {
            return 0;
        }
        while n != 0 {
            let Some(span) = self.span(gpu) else { return 0 };
            let chunk = span.size.min(n) as usize;
            let guest = self.base.wrapping_add(span.address as usize);
            let (src, dst) = if WRITE { (bytes, guest) } else { (guest, bytes) };
            // SAFETY: both spans cover this chunk. No Rust borrow crosses a
            // write notification. Preserve the copied prefix on a later hole.
            unsafe { core::ptr::copy(src, dst, chunk) };
            if WRITE {
                (self.written)(guest, chunk);
            }
            bytes = bytes.wrapping_add(chunk);
            gpu += chunk as u64;
            n -= chunk as u64;
        }
        1
    }
}

// Renderer pointer requests cap virtual ranges at 1 GiB. CPU transfers and
// the public contiguous-size query use the caller's own bound instead.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_gpu_span(guest: &Guest, gpu: u64, available: &mut MaybeUninit<u64>) -> u64 {
    let Some(span) = guest.span(gpu) else { return 0 };
    available.write(if gpu < BASE { span.size } else { span.size.min(1 << 30) });
    span.address
}

/// # Safety
/// The host owns the destination and checks guest mapping lifetimes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_gpu_read(guest: &Guest, gpu: u64, dst: *mut u8, n: u64) -> i32 {
    // SAFETY: copy from mapped guest spans into the supplied buffer.
    unsafe { guest.transfer::<false>(gpu, dst, n) }
}

/// # Safety
/// The host owns the guest destination and supplies n readable bytes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_gpu_write(guest: &Guest, gpu: u64, src: *const u8, n: u64) -> i32 {
    // SAFETY: the write specialization only reads the external source.
    unsafe { guest.transfer::<true>(gpu, src.cast_mut(), n) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_bounds_are_checked_before_adding_offsets() {
        let mut r = Request { pool: 0, physical: 0, offset: PAGE as i64, size: PAGE };
        assert!(r.valid(2 * PAGE));
        assert!(!r.valid(2 * PAGE - 1));
        r.physical = -(PAGE as i64);
        assert!(!r.valid(2 * PAGE));
        r.physical = 0;
        r.offset = i64::MIN;
        assert!(!r.valid(BASE));
        r.offset = PAGE as i64;
        r.size = u64::MAX - PAGE + 1;
        assert!(!r.valid(BASE));
    }

    #[test]
    fn alternating_pools_and_remote_retirement() {
        let pools: Vec<_> = (0..64).map(|_| hos_nvn_map_create(PAGE)).collect();
        let first = pools[0];
        let (retained, _) = lookup(first).unwrap();
        update(&retained.pages, 0, 1, PAGE);
        RECENT.set([None; 2]);
        SEARCHES.set(0);
        for i in 0..1024 {
            let gpu = pools[i & 1];
            assert_eq!(lookup(gpu).unwrap().0.gpu, gpu);
        }
        assert_eq!(SEARCHES.get(), 2);
        assert!(hos_nvn_map_find(first + 1).page.is_null());
        std::thread::spawn(move || hos_nvn_map_retire(first)).join().unwrap();
        assert!(lookup(first).is_none());
        assert_eq!(hos_nvn_page(&retained.pages[0], 0).address, PAGE);
        assert!(lookup(pools[1]).is_some());
        assert_eq!(hos_nvn_map_create(PAGE), pools[63] + PAGE);
    }

    #[test]
    fn small_changes_stop_at_the_first_unchanged_predecessor() {
        let pages = [const { AtomicU64::new(0) }; 1024];
        let mut visited = 0;
        for i in (1..1024).step_by(2) {
            visited += update(&pages, i, i + 1, (i as u64 + 1) * PAGE);
        }
        assert_eq!(visited, 1024);
        assert_eq!(hos_nvn_page(&pages[1023], PAGE - 1).size, 1);
        update(&pages, 0, 1024, PAGE);
        assert_eq!(hos_nvn_page(&pages[0], 0).size, 1024 * PAGE);
        assert_eq!(update(&pages, 1023, 1024, 0), 1024);
        assert_eq!(hos_nvn_page(&pages[0], 0).size, 1023 * PAGE);
    }

    #[test]
    fn longest_run_and_highest_page_fit_without_truncating_the_address() {
        let next = (2 * PAGE) | (((BASE / PAGE) - 2) << ADDRESS_BITS);
        let packed = AtomicU64::new(entry(PAGE, next));
        let result = hos_nvn_page(&packed, PAGE - 1);
        assert_eq!(result.address, 2 * PAGE - 1);
        assert_eq!(result.size, BASE - 2 * PAGE + 1);
        let last = AtomicU64::new(entry(BASE - PAGE, 0));
        assert_eq!(hos_nvn_page(&last, PAGE - 1).address, BASE - 1);
    }
}
