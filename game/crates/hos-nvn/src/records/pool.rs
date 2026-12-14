//! Command slots and pooled recording blocks. The host owns the memory and
//! allocation retry policy. Slot chunks stay published for process life.

use super::recording::{Command, Recorded};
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
pub(super) type Grow = extern "C" fn(*mut Slot, usize);

impl Slot {
    /// # Safety
    /// Only the recorder may rewind. A nonempty list must be unpublished
    /// before the recording storage can be reused.
    #[allow(unsafe_code)]
    pub(super) unsafe fn rewind(slot: *mut Self) -> bool {
        // SAFETY: rewind only the writer's cursor. Readers can inspect the count.
        unsafe {
            (*slot).recording.cursor = (*slot).recording.segment;
            (*slot).recording.count.load(Ordering::Relaxed) != 0
        }
    }

    /// # Safety
    /// The recorder owns the filter of a nonempty pending list.
    #[allow(unsafe_code)]
    #[unsafe(no_mangle)]
    pub(super) unsafe extern "C" fn hos_nvn_prog_clear(&self) {
        let list = self.recording.programs;
        // SAFETY: the 64 filter words immediately precede the immutable list.
        unsafe {
            let only = if self.recording.count.load(Ordering::Relaxed) == 1 { list.read() } else { 0 };
            super::counts::clear_filter(&mut *list.sub(64).cast(), only);
        }
    }

    pub(super) fn fits(&self, len: usize) -> bool {
        let r = &self.recording;
        !r.segment.is_null()
            && len <= isize::MAX as usize
            && r.end.addr().checked_sub(r.cursor.addr()).is_some_and(|room| room >= len + RESERVE)
    }

    /// # Safety
    /// Only the recorder advances the cursor, within its reserved segment.
    /// No borrow of the whole slot may span a list publication.
    #[allow(unsafe_code)]
    pub(super) unsafe fn advance(slot: *mut Self, len: usize) -> *mut u8 {
        // SAFETY: readers of the owner and pending list use separate fields.
        unsafe {
            let cursor = &mut (*slot).recording.cursor;
            let dst = *cursor;
            *cursor = dst.add(len);
            dst
        }
    }

    pub(super) fn cursor(&self) -> *mut u8 {
        self.recording.cursor
    }

    pub(super) fn programs(&self) -> *mut u64 {
        self.recording.programs
    }

    /// # Safety
    /// The writer has emitted END. Both pointers still belong to the same segment.
    #[allow(unsafe_code)]
    pub(super) unsafe fn recorded(&self) -> Recorded {
        let r = &self.recording;
        // SAFETY: the cursor is at or after the start, at most one past the end.
        let len = unsafe { r.cursor.offset_from_unsigned(r.segment) };
        Recorded { src: r.segment, len, programs: r.programs, count: r.count.load(Ordering::Relaxed) as usize }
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

// The native lock following each Slot has a platform-specific size.
#[repr(C)]
struct Slots<'a> {
    chunks: &'a [AtomicPtr<u8>; CHUNKS],
    stride: usize,
}

/// # Safety
/// The command is checked and belongs to this recorder. Published chunks
/// have the layout and lifetime required by hos_nvn_cmd_claim. A stale
/// index permits only an atomic owner check. A missing slot may be adopted
/// by the host, except during release where recover is absent.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_lookup(
    slots: &Slots<'_>,
    cmd: *mut Command,
    owner: u64,
    recover: Option<extern "C" fn(*mut Command) -> *mut Slot>,
) -> *mut Slot {
    // SAFETY: only the slot number is read from the validated guest command.
    let index = unsafe { (*cmd).slot } as usize;
    if (1..CHUNK * CHUNKS).contains(&index) {
        let base = slots.chunks[index / CHUNK].load(Ordering::Acquire);
        if !base.is_null() {
            let slot = base.wrapping_add(index % CHUNK * slots.stride).cast::<Slot>();
            // SAFETY: chunks stay live. The slot may concurrently be recycled.
            if unsafe { (*slot).owner.load(Ordering::Acquire) } == owner {
                return slot;
            }
        }
    }
    recover.map_or(ptr::null_mut(), |adopt| adopt(cmd))
}

/// # Safety
/// The caller holds cmd_lock exclusively. Each published chunk is a permanent
/// array of CHUNK records with the supplied stride and an aligned Slot prefix.
/// The allocator supplies zeroed storage or null. Slot and owner zero are reserved.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_claim(
    slots: &Slots<'_>,
    next: &mut u32,
    free: &mut u32,
    owner: u64,
    allocate: unsafe extern "C" fn(usize, usize, *const c_char) -> *mut u8,
    claimed: &mut u32,
) -> *mut Slot {
    let index = if *free != 0 { *free } else { *next };
    let Some(chunk) = slots.chunks.get(index as usize / CHUNK) else { return ptr::null_mut() };
    let mut base = chunk.load(Ordering::Relaxed);
    if base.is_null() {
        // SAFETY: the host retains the chunk, including its native locks, for process life.
        base = unsafe { allocate(CHUNK, slots.stride, c"native NVN: command buffer table".as_ptr()) };
        if base.is_null() {
            return ptr::null_mut();
        }
        chunk.store(base, Ordering::Release);
    }
    // SAFETY: only the owner word may be read concurrently. The payload is
    // zeroed on allocation or cleared on release except for its free link.
    unsafe {
        let slot = base.add(index as usize % CHUNK * slots.stride).cast::<Slot>();
        if *free == 0 {
            *next += 1;
        } else {
            *free = (*slot).recording.capacity_or_next;
            (*slot).recording.capacity_or_next = 0;
        }
        (*slot).owner.store(owner, Ordering::Release);
        *claimed = index;
        slot
    }
}

/// Search pending program lists in slot order. A nonzero count prompts
/// a locked recheck before the host follows the program pointer.
///
/// # Safety
/// The host holds cmd_lock shared. Each non-null chunk has CHUNK slots with
/// the same aligned prefix and native stride as hos_nvn_cmd_claim. Writers
/// publish counts atomically. The callback takes the slot's native read lock
/// and returns without retaining the slot or crossing a guest unwind.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_pending(
    chunks: &[AtomicPtr<u8>; CHUNKS],
    stride: usize,
    next: u32,
    serial: u64,
    listed: unsafe extern "C" fn(*mut Slot, u64) -> i32,
) -> i32 {
    let end = next as usize;
    for (index, chunk) in chunks.iter().take(end.div_ceil(CHUNK)).enumerate() {
        let base = chunk.load(Ordering::Acquire);
        if base.is_null() {
            continue;
        }
        let first = usize::from(index == 0); // slot zero is reserved
        let limit = CHUNK.min(end - index * CHUNK);
        for i in first..limit {
            let slot = base.wrapping_add(i * stride).cast::<Slot>();
            // SAFETY: cmd_lock keeps the chunk alive. Borrow only the count,
            // since recording threads can write other fields concurrently.
            let count = unsafe { (*slot).recording.count.load(Ordering::Acquire) };
            // SAFETY: the callback rechecks after locking, even if a writer
            // cleared or replaced the list between the load and the call.
            if count != 0 && unsafe { listed(slot, serial) } != 0 {
                return 1;
            }
        }
    }
    0
}

#[repr(C)]
struct Retired {
    programs: *mut u64,
    discard: *mut u8,
    capacity: usize,
}

/// Retire the allocations before the host takes cmd_lock to recycle the slot.
/// A retired filter will never be queried again, so it need not be cleared.
///
/// # Safety
/// The caller owns the matched slot until recycle. Its list has a 64-word
/// filter prefix and its segment spans base..end. The callback drains readers
/// and publishes a zero count under the native list lock before returning.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_retire(slot: *mut Slot, off: i32, unpublish: extern "C" fn(*mut Slot)) -> Retired {
    // SAFETY: this is the only writer. List readers synchronize on the count.
    if unsafe { (*slot).recording.count.load(Ordering::Relaxed) } != 0 {
        unpublish(slot);
    }
    // SAFETY: no reader can follow the list now. Return its allocation base,
    // and transfer the private segment exactly once to the pool or the host.
    unsafe {
        let r = &(*slot).recording;
        let programs = if r.programs.is_null() { ptr::null_mut() } else { r.programs.sub(64) };
        let capacity = if r.segment.is_null() { 0 } else { r.end.offset_from_unsigned(r.segment) };
        let discard = retire_segment(r.segment, capacity, off);
        Retired { programs, discard, capacity }
    }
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

/// # Safety
/// The caller transfers an exclusive aligned block of capacity bytes or null.
/// Only the returned pointer can be freed by the host.
#[allow(unsafe_code)]
unsafe fn retire_segment(base: *mut u8, capacity: usize, off: i32) -> *mut u8 {
    let Some(block) = NonNull::new(base) else { return base };
    // SAFETY: only exact classes can be reused by the next owner.
    if off == 0 && capacity.is_power_of_two() && unsafe { hos_nvn_pool_put(block, capacity.trailing_zeros()) } != 0 {
        ptr::null_mut()
    } else {
        base
    }
}

#[repr(C)]
#[derive(Default)]
struct Growth {
    previous: usize,
    capacity: usize,
    discard: *mut u8,
}

/// Grow a full recording segment. The host keeps its allocation retry policy.
/// Zero capacity leaves the old segment untouched. On success only `discard`
/// may be freed by the host. A recycled block may already have another owner.
///
/// # Safety
/// The caller owns the slot's recording segment. It is null or an aligned
/// heap block with the cursor between its base and one-past end, inclusive.
/// The allocator returns fresh, disjoint storage from the same heap or null.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_segment_grow(slot: *mut Slot, need: usize, pool_off: i32, allocate: Allocate) -> Growth {
    // SAFETY: only this recorder can access the three segment pointers.
    let (previous, cursor, end) = unsafe {
        let r = &(*slot).recording;
        (r.segment, r.cursor, r.end)
    };
    let (old, used) = if previous.is_null() {
        (0, 0)
    } else {
        // SAFETY: both offsets are within or one past the same block.
        unsafe { (end.offset_from_unsigned(previous), cursor.offset_from_unsigned(previous)) }
    };
    let capacity = hos_nvn_segment_capacity(used, need);
    if capacity == 0 {
        return Growth::default();
    }
    // SAFETY: the host supplies the same allocator used for recording copies.
    let (base, _) = unsafe { acquire(capacity, pool_off, allocate, c"native NVN: recording buffer") };
    if base.is_null() {
        return Growth::default();
    }
    if !previous.is_null() {
        // SAFETY: the two blocks are disjoint. Preserve padding in the raw prefix.
        unsafe { base.copy_from_nonoverlapping(previous, used) };
    }
    // SAFETY: the previous block is no longer needed by this recorder.
    let discard = unsafe { retire_segment(previous, old, pool_off) };
    // SAFETY: the prefix fits. Leave the concurrently inspected slot fields alone.
    unsafe {
        (*slot).recording.segment = base;
        (*slot).recording.cursor = base.add(used);
        (*slot).recording.end = base.add(capacity);
    }
    Growth { previous: old, capacity, discard }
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
        let slots = Slots { chunks: &chunks, stride: size_of::<Slot>() };
        for start in [1, (CHUNKS * CHUNK) as u32] {
            let (mut next, mut free, mut index) = (start, 0, 0);
            // SAFETY: private empty table, no storage returned on allocation failure.
            let slot = unsafe { hos_nvn_cmd_claim(&slots, &mut next, &mut free, 1, fail, &mut index) };
            assert!(slot.is_null());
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
        let segment = words.as_mut_ptr().cast::<u8>();
        let end = segment.wrapping_add(INITIAL);
        let mut slot = Slot {
            owner: AtomicU64::new(1),
            recording: Recording { segment, cursor: end, end, ..Recording::default() },
        };
        for need in [1, usize::MAX] {
            // SAFETY: exclusive aligned block. The pool is disabled and the allocation fails.
            let result = unsafe { hos_nvn_segment_grow(&mut slot, need, 1, fail) };
            assert!(result.capacity == 0 && result.discard.is_null());
            let r = &slot.recording;
            assert_eq!((r.segment, r.cursor, r.end), (segment, end, end));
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
