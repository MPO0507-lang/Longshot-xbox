//! Command slots and pooled recording blocks. The host owns the memory and
//! allocation retry policy. Slot chunks stay published for process life.

use core::ffi::{CStr, c_char};
use core::mem::MaybeUninit;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

const MIN: u32 = 6;
const MAX: u32 = 26;
const KEEP: usize = 64 << 20;
const RESERVE: usize = 24;
const INITIAL: usize = 64 << 10;

const CHUNK: usize = 1024;
const CHUNKS: usize = 4096;

// Only the prefix of cmd_rec. Its trailing native lock stays with the host.
// A stale slot number can cause a concurrent owner check, even during reuse.
#[repr(C)]
pub(super) struct Slot {
    owner: AtomicU64,
    recording: Recording,
}

#[derive(Default)]
#[repr(C)]
struct Recording {
    segment: *mut u8,
    cursor: *mut u8,
    end: *mut u8,
    programs: *mut u64,
    count: AtomicU32,
    // Unused after release. Link retired slots here instead of growing a stack.
    capacity_or_next: u32,
}

const _: () = {
    assert!(size_of::<Slot>() == 48 && align_of::<Slot>() == 8);
    assert!(core::mem::offset_of!(Slot, recording) == 8);
    assert!(core::mem::offset_of!(Recording, programs) == 24);
    assert!(core::mem::offset_of!(Recording, count) == 32);
    assert!(core::mem::offset_of!(Recording, capacity_or_next) == 36);
};

pub(super) type Reallocate = unsafe extern "C" fn(*mut u8, usize, *const c_char) -> *mut u8;

impl Slot {
    pub(super) fn programs(&self) -> *mut u64 {
        self.recording.programs
    }

    /// # Safety
    /// Only the recording thread may append. Readers acquire the count under
    /// plock and inspect just that prefix. Growth and reset still take plock.
    #[allow(unsafe_code)]
    pub(super) unsafe fn try_append_program(&self, serial: u64) -> bool {
        let r = &self.recording;
        let n = r.count.load(Ordering::Relaxed);
        if n == r.capacity_or_next {
            return false;
        }
        // SAFETY: this word belongs to the writer until the release store.
        unsafe { r.programs.add(n as usize).write(serial) };
        r.count.store(n + 1, Ordering::Release);
        true
    }

    /// # Safety
    /// Only the writer may grow this full list. The host must publish the
    /// replacement under plock and free the old allocation after unlocking.
    #[cold]
    #[allow(unsafe_code)]
    pub(super) unsafe fn grow_programs(
        slot: *mut Self,
        serial: u64,
        allocate: Reallocate,
        publish: extern "C" fn(*mut Slot, *mut u64, u32),
    ) -> Option<*mut u64> {
        // SAFETY: the writer owns the slot. No reference spans publication.
        let r = unsafe { &(*slot).recording };
        let n = r.capacity_or_next;
        let list = r.programs;
        // Build a replacement outside the lock. The old prefix may still have
        // readers, so the allocator must never resize that storage in place.
        let cap = if n == 0 { 16 } else { n.checked_mul(2)? };
        let bytes = (64 + cap as usize) * size_of::<u64>();
        // SAFETY: the host supplies fresh aligned storage or null. A full
        // nonempty list has the 64 initialized filter words immediately before it.
        unsafe {
            let base = allocate(ptr::null_mut(), bytes, c"native NVN: recordings' programs".as_ptr()).cast::<u64>();
            if base.is_null() {
                return None;
            }
            if n == 0 {
                base.write_bytes(0, 64);
            } else {
                list.sub(64).copy_to_nonoverlapping(base, 64 + n as usize);
            }
            let grown = base.add(64);
            grown.add(n as usize).write(serial);
            publish(slot, grown, cap);
            Some(grown)
        }
    }
}

/// # Safety
/// The caller holds cmd_lock exclusively. Each published chunk is a permanent
/// array of CHUNK records with the supplied stride and an aligned Slot prefix.
/// The allocator supplies zeroed storage or null. Slot and owner zero are reserved.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_claim(
    chunks: &[AtomicPtr<u8>; CHUNKS],
    stride: usize,
    next: &mut u32,
    free: &mut u32,
    owner: u64,
    allocate: unsafe extern "C" fn(usize, usize, *const c_char) -> *mut u8,
) -> u32 {
    let index = if *free != 0 { *free } else { *next };
    let Some(chunk) = chunks.get(index as usize / CHUNK) else { return 0 };
    let mut base = chunk.load(Ordering::Relaxed);
    if base.is_null() {
        // SAFETY: the host retains the chunk, including its native locks, for process life.
        base = unsafe { allocate(CHUNK, stride, c"native NVN: command buffer table".as_ptr()) };
        if base.is_null() {
            return 0;
        }
        chunk.store(base, Ordering::Release);
    }
    // SAFETY: only the owner word may be read concurrently. The payload is
    // zeroed on allocation or cleared on release except for its free link.
    unsafe {
        let slot = base.add(index as usize % CHUNK * stride).cast::<Slot>();
        if *free == 0 {
            *next += 1;
        } else {
            *free = (*slot).recording.capacity_or_next;
            (*slot).recording.capacity_or_next = 0;
        }
        (*slot).owner.store(owner, Ordering::Release);
    }
    index
}

/// # Safety
/// Under exclusive cmd_lock, the owner has returned its segment and programs.
/// No list reader remains. Only concurrent atomic owner checks are permitted.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_recycle(slot: *mut Slot, index: u32, free: &mut u32) {
    // SAFETY: retire the owner separately so clearing the payload never writes
    // over a concurrent atomic load or touches the platform-specific lock.
    unsafe {
        (*slot).owner.store(0, Ordering::Release);
        (*slot).recording = Recording { capacity_or_next: *free, ..Recording::default() };
    }
    *free = index;
}

struct Bin {
    head: Option<NonNull<u8>>,
    bytes: usize,
}

// SAFETY: returning a block transfers exclusive ownership to the bin. The pool
// mutex guards every link and a block can be taken by any recording thread.
#[allow(unsafe_code)]
unsafe impl Send for Bin {}

type Bins = [Bin; MAX as usize + 1];
static POOL: Mutex<Bins> = Mutex::new([const { Bin { head: None, bytes: 0 } }; MAX as usize + 1]);

// Zero signals an impossible allocation. Segment differences must fit ptrdiff_t.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_segment_capacity(used: usize, need: usize) -> usize {
    used.checked_add(need)
        .and_then(|n| n.checked_add(RESERVE))
        .and_then(|n| n.max(INITIAL).checked_next_power_of_two())
        .filter(|&n| n <= isize::MAX as usize)
        .unwrap_or(0)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_pool_class(size: usize) -> u32 {
    (usize::BITS - size.saturating_sub(1).leading_zeros()).clamp(MIN, MAX + 1)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_pool_take(size: usize, out: &mut MaybeUninit<u32>) -> *mut u8 {
    let class = hos_nvn_pool_class(size);
    out.write(class);
    take(class)
}

#[allow(unsafe_code)]
fn take(class: u32) -> *mut u8 {
    if class > MAX {
        return ptr::null_mut();
    }
    let mut bins = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let bin = &mut bins[class as usize];
    let Some(block) = bin.head else { return ptr::null_mut() };
    // SAFETY: put initialized this link in an aligned block. Its lifetime in the
    // bin ends when we detach it. The caller resumes exclusive ownership.
    bin.head = unsafe { block.cast::<Option<NonNull<u8>>>().read() };
    bin.bytes -= 1 << class;
    block.as_ptr()
}

/// # Safety
/// The caller exclusively owns a retired, pointer-aligned heap block of this
/// class. A return of one transfers ownership. On zero the caller must free it.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_pool_put(block: NonNull<u8>, class: u32) -> i32 {
    // SAFETY: this is a single transfer under the same ownership contract.
    i32::from(unsafe { ReturnBatch::default().put(block, class) })
}

/// Acquire the pool lock on the first reusable class. Heap-only batches
/// never need it. Drop the guard before calling any allocator or host code.
#[derive(Default)]
pub(super) struct ReturnBatch(Option<MutexGuard<'static, Bins>>);

impl ReturnBatch {
    /// # Safety
    /// The caller exclusively owns this aligned block of the given class.
    /// On success the pool takes ownership. On failure it remains the caller's.
    #[allow(unsafe_code)]
    pub(super) unsafe fn put(&mut self, block: NonNull<u8>, class: u32) -> bool {
        if !(MIN..=MAX).contains(&class) {
            return false;
        }
        let bins = self.0.get_or_insert_with(|| POOL.lock().unwrap_or_else(|e| e.into_inner()));
        let bin = &mut bins[class as usize];
        let size = 1 << class;
        if bin.bytes + size > KEEP {
            return false;
        }
        // SAFETY: even the smallest class fits the link. All old readers have retired.
        unsafe { block.cast::<Option<NonNull<u8>>>().write(bin.head) };
        bin.head = Some(block);
        bin.bytes += size;
        true
    }
}

pub(super) type Allocate = unsafe extern "C" fn(usize, *const c_char) -> *mut u8;

pub(super) fn block_bytes(class: u32, requested: usize) -> usize {
    if (MIN..=MAX).contains(&class) { 1 << class } else { requested }
}

/// # Safety
/// The callback must return fresh aligned storage from the host heap or null.
#[allow(unsafe_code)]
pub(super) unsafe fn acquire(size: usize, pool_off: i32, allocate: Allocate, what: &CStr) -> (*mut u8, u32) {
    let class = if pool_off == 0 { hos_nvn_pool_class(size) } else { MAX + 1 };
    let mut block = take(class);
    if block.is_null() {
        let bytes = block_bytes(class, size);
        // SAFETY: the host borrows the label only during this allocation.
        block = unsafe { allocate(bytes, what.as_ptr()) };
    }
    (block, class)
}

#[repr(C)]
#[derive(Default)]
struct Growth {
    base: *mut u8,
    capacity: usize,
    discard: *mut u8,
}

/// Grow a full recording segment. The host keeps its allocation retry policy.
/// A null base leaves the old segment untouched. On success only `discard`
/// may be freed by the host. A recycled block may already have another owner.
///
/// # Safety
/// The caller transfers an exclusive, pointer-aligned heap block of `old`
/// bytes with a `used` prefix, or null with both lengths zero. The allocator
/// returns fresh, disjoint storage from the same heap or null.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_segment_grow(
    previous: *mut u8,
    old: usize,
    used: usize,
    need: usize,
    pool_off: i32,
    allocate: Allocate,
) -> Growth {
    let capacity = hos_nvn_segment_capacity(used, need);
    if capacity == 0 {
        return Growth::default();
    }
    // SAFETY: the host supplies the same allocator used for recording copies.
    let (base, _) = unsafe { acquire(capacity, pool_off, allocate, c"native NVN: recording buffer") };
    if base.is_null() {
        return Growth::default();
    }
    let mut discard = previous;
    if let Some(block) = NonNull::new(previous) {
        // SAFETY: the two blocks are disjoint. Preserve padding in the raw prefix.
        unsafe { base.copy_from_nonoverlapping(previous, used) };
        // SAFETY: the previous block is now retired. Pool only exact classes.
        if pool_off == 0 && old.is_power_of_two() && unsafe { hos_nvn_pool_put(block, old.trailing_zeros()) } != 0 {
            discard = ptr::null_mut();
        }
    }
    Growth { base, capacity, discard }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(unsafe_code)]
    fn failed_slot_claim_leaves_table_and_index_unchanged() {
        extern "C" fn fail(_: usize, _: usize, _: *const c_char) -> *mut u8 {
            ptr::null_mut()
        }
        let chunks = [const { AtomicPtr::new(ptr::null_mut()) }; CHUNKS];
        for start in [1, (CHUNKS * CHUNK) as u32] {
            let (mut next, mut free) = (start, 0);
            // SAFETY: private empty table, no storage returned on allocation failure.
            let index = unsafe { hos_nvn_cmd_claim(&chunks, size_of::<Slot>(), &mut next, &mut free, 1, fail) };
            assert_eq!((index, next, free), (0, start, 0));
            assert!(chunks.iter().all(|chunk| chunk.load(Ordering::Relaxed).is_null()));
        }
    }

    #[test]
    #[allow(unsafe_code)]
    fn failed_program_growth_preserves_list_and_filter() {
        extern "C" fn fail(_: *mut u8, _: usize, _: *const c_char) -> *mut u8 {
            ptr::null_mut()
        }
        let mut words = [42u64; 64 + 16];
        extern "C" fn unexpected(_: *mut Slot, _: *mut u64, _: u32) {
            unreachable!("failed growth must not publish");
        }
        let mut slot = Slot {
            owner: AtomicU64::new(1),
            recording: Recording {
                programs: words[64..].as_mut_ptr(),
                count: AtomicU32::new(16),
                capacity_or_next: 16,
                ..Recording::default()
            },
        };
        // SAFETY: the single writer owns all 64 filter words and 16 serials.
        assert!(unsafe { Slot::grow_programs(&mut slot, 43, fail, unexpected) }.is_none());
        assert_eq!(slot.recording.count.load(Ordering::Relaxed), 16);
        assert_eq!(slot.programs(), words[64..].as_mut_ptr());
        assert_eq!(words, [42; 80]);
    }

    #[test]
    fn growth_retains_the_reserve_and_rejects_overflow() {
        assert_eq!(hos_nvn_segment_capacity(0, 0), INITIAL);
        assert_eq!(hos_nvn_segment_capacity(INITIAL - RESERVE, 0), INITIAL);
        assert_eq!(hos_nvn_segment_capacity(INITIAL - RESERVE, 1), INITIAL * 2);
        assert_eq!(hos_nvn_segment_capacity(1, usize::MAX), 0);
        assert_eq!(hos_nvn_segment_capacity(0, usize::MAX - 1), 0);
        assert_eq!(hos_nvn_segment_capacity(0, isize::MAX as usize), 0);
    }

    #[test]
    #[allow(unsafe_code)]
    fn failed_growth_preserves_the_original_segment() {
        extern "C" fn fail(_: usize, _: *const c_char) -> *mut u8 {
            ptr::null_mut()
        }
        let mut words = vec![0xabba_u64; INITIAL / 8];
        for need in [1, usize::MAX] {
            // SAFETY: exclusive aligned block. The pool is disabled and the allocation fails.
            let result = unsafe { hos_nvn_segment_grow(words.as_mut_ptr().cast(), INITIAL, INITIAL, need, 1, fail) };
            assert!(result.base.is_null() && result.discard.is_null());
            assert!(words.iter().all(|&word| word == 0xabba));
        }
    }

    #[test]
    #[allow(unsafe_code)]
    fn retired_blocks_can_be_reused_on_another_thread_in_reverse_order() {
        for id in [1_u64, 2] {
            let block = NonNull::from(Box::leak(Box::new([id; 8])));
            // SAFETY: each 64-byte block is aligned, exclusively owned and retired here.
            assert_eq!(unsafe { hos_nvn_pool_put(block.cast(), MIN) }, 1);
        }
        std::thread::spawn(|| {
            let mut class = MaybeUninit::uninit();
            for id in [2, 1] {
                let block = hos_nvn_pool_take(64, &mut class);
                assert!(!block.is_null());
                // SAFETY: this test is the only pool user in the unit test process.
                // Each detached block came from a Box above. The first word was the link.
                let block = unsafe { Box::from_raw(block.cast::<[u64; 8]>()) };
                assert_eq!(block[1], id);
            }
            assert!(hos_nvn_pool_take(64, &mut class).is_null());
        })
        .join()
        .unwrap();
    }
}
