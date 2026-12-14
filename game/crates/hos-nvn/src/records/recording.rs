//! Boundaries of a recording and the flat copy handed to replay.

use super::{Buffer, Header, Range, Record, hos_nvn_resolve_deferred, pool};
use core::ffi::c_void;
use core::mem::{MaybeUninit, offset_of};
use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};

const BEGIN: u32 = 2;
const COPY_MAGIC: u64 = 0x59504f43444d43;

/// # Safety
/// The caller acquired the count of an immutable prefix of the 16 watch slots.
/// Later slots can still be written by other recording threads.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_watch_calls(handles: *const u64, count: u32, handle: u64) -> u32 {
    static LOGGED: AtomicU32 = AtomicU32::new(0);
    // SAFETY: only the published slots are borrowed. A reused address can match more than once.
    let published = unsafe { core::slice::from_raw_parts(handles, count as usize) };
    let hits = published.iter().filter(|&&h| h == handle).count() as u32;
    if hits == 0 {
        return 0;
    }
    // The limit is shared by calls and copies, independently of the original draw logs.
    LOGGED
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| (n < 60).then_some((n + hits).min(60)))
        .map_or(0, |n| hits.min(60 - n))
}

// The guest object contains counters and a host slot number, never a segment pointer.
#[repr(C)]
#[derive(Default)]
pub(super) struct Command {
    magic: u32,
    recording: u32,
    slot: u32,
    slot_pad: u32,
    guest_flags: u64,
    reserved_18: u64,
    inline_cur: u64,
    inline_end: u64,
    callback: u64,
    callback_data: u64,
    reserved_40: u64,
    ctl: u64,
    ctl_size: u64,
    game_size: u64,
    cmd_used: u64,
    ctl_used: u64,
    rec_start: u64,
    hw_used: u64,
    last_rec: u64,
    hw_start: u64,
}

/// # Safety
/// The caller owns an uncharged record of size bytes and the checked command's
/// counters. The payload has room for len bytes from the disjoint guest source.
/// The source can overlap the command or be null when empty.
#[allow(unsafe_code)]
pub(super) unsafe fn copy_array(cmd: *mut Command, size: usize, charge: u64, dst: *mut u8, src: *const u8, len: usize) {
    // SAFETY: all spans have been checked. Keep the command raw because the
    // guest can bind the counters themselves. In that case the copy must see
    // the physical size that REC charged before hw_fix corrected it.
    unsafe {
        let hw = (*cmd).hw_used;
        (*cmd).cmd_used = (*cmd).cmd_used.wrapping_add(size as u64);
        if len != 0 {
            if src.addr() < cmd.addr() + size_of::<Command>() && cmd.addr() < src.addr() + len {
                (*cmd).hw_used = hw.wrapping_add(size as u64);
                (*cmd).last_rec = size as u64;
            }
            dst.copy_from_nonoverlapping(src, len);
        }
        (*cmd).hw_used = hw.wrapping_add(charge);
        (*cmd).last_rec = charge;
    }
}

impl<T> Record<T> {
    /// # Safety
    /// The caller reserved exactly one aligned record without charging it.
    /// The recording thread owns the checked command's counters.
    #[allow(unsafe_code)]
    pub(super) unsafe fn emit(self, dst: &mut MaybeUninit<Self>, cmd: *mut Command, charge: u64) {
        // SAFETY: cmd_object checked the span and alignment. Only the counters
        // belong to this operation. Other guest fields need not be initialized.
        unsafe {
            (*cmd).cmd_used = (*cmd).cmd_used.wrapping_add(size_of::<Self>() as u64);
            (*cmd).hw_used = (*cmd).hw_used.wrapping_add(charge);
            (*cmd).last_rec = charge;
        }
        dst.write(self);
    }
}

/// # Safety
/// The host checked a positive count of initialized guest ranges and reserved
/// that many aligned, disjoint records. If src overlaps cmd the caller saved
/// the first range in separate storage before acquiring the command slot.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_bind_ranges(
    dst: *mut MaybeUninit<Record<Buffer>>,
    cmd: *mut Command,
    src: *const Range,
    x: &[u64; 3],
    op: u32,
    count: u32,
    first_if_overlapping: Option<&Range>,
) {
    const SIZE: u64 = size_of::<Record<Buffer>>() as u64;
    let record = |i: usize, range| {
        let buffer = Buffer { stage: x[1] as i32, index: (x[2] as i32).wrapping_add(i as i32), range };
        Record::new(op, buffer)
    };
    // SAFETY: the command counters belong to the recorder. Keep the guest
    // source raw so it sees earlier stores, including at unaligned addresses.
    unsafe {
        let records = core::slice::from_raw_parts_mut(dst, count as usize);
        if let Some(&first) = first_if_overlapping {
            for (i, slot) in records.iter_mut().enumerate() {
                let range = if i == 0 { first } else { src.add(i).read_unaligned() };
                record(i, range).emit(slot, cmd, 20);
            }
            return;
        }
        (*cmd).cmd_used = (*cmd).cmd_used.wrapping_add(u64::from(count) * SIZE);
        (*cmd).hw_used = (*cmd).hw_used.wrapping_add(u64::from(count) * 20);
        (*cmd).last_rec = 20;
        for (i, slot) in records.iter_mut().enumerate() {
            slot.write(record(i, src.add(i).read_unaligned()));
        }
    }
}

#[repr(C)]
struct CopyPrefix {
    magic: u64,
    bytes: u64,
    class: u32,
    programs: u32,
    queued: u64,
}

#[repr(C)]
struct RecordingNode {
    control: u64,
    copy: *mut u8,
    next: *mut RecordingNode,
    marked: i32,
    embedded: i32,
}

#[repr(C)]
struct Retired {
    prefix: *mut CopyPrefix,
    after: u64,
    owned: i32,
}

#[repr(C)]
struct Retirement {
    serials: *mut u64,
    len: usize,
    capacity: usize,
    bytes: u64,
    grow: pool::Reallocate,
}

#[repr(C)]
struct Releases {
    entries: *mut Retired,
    len: usize,
    capacity: usize,
    after: u64,
    grow: unsafe extern "C" fn(*mut usize) -> *mut Retired,
}

const _: () = {
    assert!(size_of::<Command>() == 144 && offset_of!(Command, cmd_used) == 96);
    assert!(offset_of!(Command, callback) == 48 && offset_of!(Command, ctl) == 72);
    assert!(offset_of!(Command, rec_start) == 112 && offset_of!(Command, hw_start) == 136);
    assert!(offset_of!(Command, hw_used) == 120 && offset_of!(Command, last_rec) == 128);
    assert!(size_of::<CopyPrefix>() == 32 && offset_of!(CopyPrefix, queued) == 24);
    assert!(size_of::<RecordingNode>() == 32 && align_of::<RecordingNode>() == 8);
    assert!(offset_of!(RecordingNode, copy) == 8 && offset_of!(RecordingNode, next) == 16);
    assert!(offset_of!(RecordingNode, marked) == 24 && offset_of!(RecordingNode, embedded) == 28);
    assert!(size_of::<Retired>() == 24 && offset_of!(Retired, owned) == 16);
    assert!(size_of::<Retirement>() == 40 && offset_of!(Retirement, grow) == 32);
    assert!(size_of::<Releases>() == 40 && offset_of!(Releases, grow) == 32);
};

const HELD: u64 = 1 << 63;
const SUBMITTING: u64 = 1 << 62;
const FLUSHES: usize = 64;

#[repr(C)]
struct Held {
    count: i32,
    handles: [u64; 64],
    copies: u64,
}

const _: () = {
    assert!(size_of::<Held>() == 528 && offset_of!(Held, handles) == 8 && offset_of!(Held, copies) == 520);
};

/// # Safety
/// The host holds held_lock and has flushed a full queue. The three arrays
/// describe the same 0..=64 entries. Originals satisfy hos_nvn_publish_marks.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_hold(
    batches: &mut [Held; 256],
    pending: &AtomicI32,
    generation: u64,
    handles: *const u64,
    originals: *const u64,
    made: *const i32,
    count: usize,
    token: u64,
) {
    let index = pending.load(Ordering::Relaxed);
    let batch = &mut batches[index as usize];
    batch.count = count as i32;
    // SAFETY: capture the replay handles separately from the originals whose
    // marks we settle. No slot is visible until the release store below.
    unsafe {
        crate::queue::copy_handles(batch.handles.as_mut_ptr(), handles.cast(), count);
        batch.copies = hos_nvn_publish_marks(originals, made, count, token, HELD | generation);
    }
    pending.store(index + 1, Ordering::Release);
}

/// # Safety
/// The caller holds held_lock over the static, zero-initialized queue. Each
/// batch owns its copies and borrows its original recordings until pushed.
/// Callbacks consume the handle values without retaining the array itself.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_flush(
    batches: &[Held; 256],
    count: &AtomicI32,
    generation: &AtomicU64,
    flushes: &[AtomicU64; FLUSHES],
    push: unsafe extern "C" fn(*const u64, i32),
    pushed: extern "C" fn() -> u64,
    retire: unsafe extern "C" fn(*const u64, u64, i32, u64),
) {
    let pending = &batches[..count.load(Ordering::Relaxed) as usize];
    for batch in pending {
        // SAFETY: the host validated count in 0..=64 before enqueueing.
        unsafe { push(batch.handles.as_ptr(), batch.count) };
    }

    // Other queues can push between these submissions. Sample once at the
    // end, and publish the position before anyone sees a completed flush.
    let after = pushed();
    let index = generation.load(Ordering::Relaxed);
    flushes[index as usize % FLUSHES].store(after, Ordering::Release);
    generation.store(index.wrapping_add(1), Ordering::Release);
    count.store(0, Ordering::Release);

    // A fence must stop counting held jobs before retirement can wait on
    // copy_lock. held_lock still prevents the batches from being reused.
    for batch in pending {
        if batch.copies != 0 {
            // SAFETY: the mask only selects the batch's submission-owned copies.
            unsafe { retire(batch.handles.as_ptr(), batch.copies, batch.count, after) };
        }
    }
}

// Matches hos_nvn_claim_result in host/nvn_records.h.
#[repr(i32)]
enum Claim {
    Corrupt = -1,
    NeedProgress = 0,
    Original = 1,
    Repeated = 2,
    AnotherSubmit = 3,
    Behind = 4,
}

/// # Safety
/// The caller holds resolve_lock and keeps the prefix, its flattened stream
/// and the flush ring live. The guest callback checks ranges as for
/// hos_nvn_resolve_deferred. Progress is sampled outside the lock and can be
/// stale, so each retry starts by acquiring the current mark.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_claim(
    prefix: *mut CopyPrefix,
    token: u64,
    done: u64,
    generation: &AtomicU64,
    flushes: &[AtomicU64; FLUSHES],
    guest: unsafe extern "C" fn(u64, u64) -> *mut c_void,
    bad: &mut Header,
    queued: &mut u64,
) -> Claim {
    // SAFETY: the length is immutable. Only the aligned mark changes concurrently.
    let (bytes, mark) = unsafe { ((*prefix).bytes, AtomicU64::from_ptr(&raw mut (*prefix).queued)) };
    if bytes < size_of::<CopyPrefix>() as u64 || bytes > isize::MAX as u64 {
        return Claim::Corrupt;
    }
    let stream = prefix.wrapping_add(1).cast();
    let len = bytes as usize - size_of::<CopyPrefix>();
    let mut old = mark.load(Ordering::Acquire);
    let write = loop {
        if old == token {
            return Claim::Repeated;
        }
        if old & SUBMITTING != 0 {
            return Claim::AnotherSubmit;
        }
        let at = hos_nvn_mark_position(old, generation, flushes);
        // Once replay has passed, the write pass compares each bind already.
        // While replay may still read it, only identical binds can be shared.
        let writable = at == 0 || (done != u64::MAX && at <= done);
        if !writable {
            // SAFETY: this pass never writes. No guest data survives a lock handoff.
            match unsafe { hos_nvn_resolve_deferred(stream, len, 0, guest, bad) } {
                0 => {}
                1 if done == u64::MAX => return Claim::NeedProgress,
                1 => {
                    *queued = at;
                    return Claim::Behind;
                }
                _ => return Claim::Corrupt,
            }
        }
        match mark.compare_exchange(old, token, Ordering::Acquire, Ordering::Acquire) {
            Ok(_) => break writable,
            Err(current) => old = current,
        }
    };
    // SAFETY: for a write, this submission now holds the token and all previous
    // readers have passed. A shared, unchanged recording skips this pass.
    if write && unsafe { hos_nvn_resolve_deferred(stream, len, 1, guest, bad) } < 0 {
        return Claim::Corrupt;
    }
    Claim::Original
}

/// # Safety
/// The two private submission arrays have count entries (at most 64).
/// Only claims and held in-place updates have live originals. A successful
/// publication can let retirement free that original before the next entry.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_publish_marks(
    handles: *const u64,
    made: *const i32,
    count: usize,
    token: u64,
    to: u64,
) -> u64 {
    // SAFETY: both arrays are local to the submitting thread. Do not follow
    // a handle until we know the submission still owns its mark.
    let made = unsafe { core::slice::from_raw_parts(made, count) };
    let mut copies = 0;
    for (i, &kind) in made.iter().enumerate() {
        let claim = match kind {
            0 => token,
            1 => {
                copies |= 1 << i;
                continue;
            }
            2 if to & HELD != 0 => 0,
            _ => continue, // repeated claim or an unheld in-place rewrite
        };
        // SAFETY: the live mark is in the prefix just before the stream.
        // Borrow neither the stream nor the rest of the prefix.
        unsafe {
            let handle = handles.add(i).read();
            let prefix = core::ptr::with_exposed_provenance_mut::<CopyPrefix>(handle as usize).sub(1);
            publish_mark(&raw mut (*prefix).queued, claim, to);
        }
    }
    copies
}

/// # Safety
/// The aligned mark remains live until publication. Retirement may then
/// free it immediately, even before returning to the caller.
#[allow(unsafe_code)]
unsafe fn publish_mark(mark: *mut u64, token: u64, to: u64) {
    // SAFETY: all concurrent users access the mark atomically. Its last use
    // here is the exchange that allows retirement.
    let mark = unsafe { AtomicU64::from_ptr(mark) };
    if token != 0 {
        let _ = mark.compare_exchange(token, to, Ordering::Release, Ordering::Relaxed);
        return;
    }

    // Diagnostic in-place rewrites have no token. Under held_lock a later
    // flush supersedes an earlier flush, but another submit keeps its claim.
    let mut old = mark.load(Ordering::Acquire);
    while old & SUBMITTING == 0 && old != to {
        match mark.compare_exchange(old, to, Ordering::Release, Ordering::Acquire) {
            Ok(_) => return,
            Err(current) => old = current,
        }
    }
}

// Each generation becomes visible after the host publishes its last push.
// For generations older than the ring, the oldest retained position is conservative.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_mark_position(mark: u64, generation: &AtomicU64, flushes: &[AtomicU64; FLUSHES]) -> u64 {
    if mark & HELD != 0 {
        let requested = mark & !HELD;
        let done = generation.load(Ordering::Acquire);
        if requested >= done {
            return u64::MAX;
        }
        let at = requested.max(done.saturating_sub(FLUSHES as u64));
        flushes[at as usize % FLUSHES].load(Ordering::Acquire)
    } else if mark & SUBMITTING != 0 {
        u64::MAX
    } else {
        mark
    }
}

/// # Safety
/// Under copy_lock, the host reserves one free entry per set bit. Each bit
/// selects a valid submission-owned handle with an allocated prefix. The
/// handle array is disjoint from the destination and lives for this call.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_add_copies(mut dead: *mut Retired, handles: *const u64, mut copies: u64, after: u64) {
    while copies != 0 {
        let index = copies.trailing_zeros() as usize;
        // SAFETY: only set bits are read. The guest's originals are never
        // followed, and one destination slot is consumed per iteration.
        unsafe {
            let handle = handles.add(index).read();
            let prefix = core::ptr::with_exposed_provenance_mut::<CopyPrefix>(handle as usize).sub(1);
            dead.write(Retired { prefix, after, owned: 1 });
            dead = dead.add(1);
        }
        copies &= copies - 1;
    }
}

/// # Safety
/// The caller holds copy_lock over n distinct live copies including their
/// serial tails. Only the aligned queue mark can change concurrently. The
/// host owns the separate serial array, with len initialized entries and
/// capacity slots. Its allocator preserves existing entries on growth.
/// SIZE_MAX is fatal. On success the host drains the suffix from the end.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_retire(
    dead: *mut Retired,
    n: usize,
    done: u64,
    own_only: i32,
    generation: &AtomicU64,
    flushes: &[AtomicU64; FLUSHES],
    first: &mut u64,
    first_owned: &mut u64,
    out: &mut Retirement,
) -> usize {
    *first = u64::MAX;
    *first_owned = u64::MAX;
    out.bytes = 0;
    if n == 0 {
        return 0;
    }
    // SAFETY: the writer lock excludes both growth and concurrent iteration.
    let entries = unsafe { core::slice::from_raw_parts_mut(dead, n) };
    let mut pending = n;
    let mut serials = 0;
    let mut i = 0;
    while i < pending {
        let entry = &entries[i];
        let owned = entry.owned != 0;
        let mut at = entry.after;
        if !owned {
            // SAFETY: the retired copy remains allocated, with the mark shared atomically with submitters.
            let queued = unsafe { AtomicU64::from_ptr(&raw mut (*entry.prefix).queued) };
            at = at.max(hos_nvn_mark_position(queued.load(Ordering::Acquire), generation, flushes));
        }
        if at <= done && (owned || own_only == 0) {
            // SAFETY: both immutable fields describe the same live allocation.
            // The disjoint copy blocks bound both sums by address space.
            unsafe {
                serials += (*entry.prefix).programs as usize;
                out.bytes += (*entry.prefix).bytes;
            }
            pending -= 1;
            entries.swap(i, pending);
            continue;
        }
        // A submission token can settle without the replay moving. Recheck at
        // this same position on a full walk, but it never blocks an owned copy.
        *first = (*first).min(if at == u64::MAX { done } else { at });
        if owned {
            *first_owned = (*first_owned).min(at);
        }
        i += 1;
    }
    if serials == 0 {
        return pending;
    }
    out.bytes += (serials * size_of::<u64>()) as u64;
    let Some(end) = out.len.checked_add(serials) else { return usize::MAX };
    if end > isize::MAX as usize / size_of::<u64>() / 2 {
        return usize::MAX;
    }
    if end > out.capacity {
        // The entire large array goes to the post-unlock reader. Only small
        // batches reuse their allocation across retirement walks.
        let capacity = end.max(256);
        // SAFETY: the previous buffer belongs to this allocator and no
        // references survive relocation. The checked capacity fits ptrdiff_t.
        let data = unsafe {
            (out.grow)(out.serials.cast(), capacity * size_of::<u64>(), c"native NVN: let-go copies' serials".as_ptr())
        };
        if data.is_null() {
            return usize::MAX;
        }
        out.serials = data.cast();
        out.capacity = capacity;
    }
    // Swap-removal stores the oldest eligible entry at the end. Preserve
    // that order and copy the serials before any pool block can be reused.
    for entry in entries[pending..].iter().rev() {
        // SAFETY: the immutable serials immediately follow the record bytes.
        // The host buffer has room for the exact sum of all the tails.
        unsafe {
            let count = (*entry.prefix).programs as usize;
            if count == 0 {
                continue;
            }
            let src = entry.prefix.cast::<u8>().add((*entry.prefix).bytes as usize).cast::<u64>();
            let dst = out.serials.add(out.len);
            if count == 1 {
                dst.write(src.read());
            } else {
                dst.copy_from_nonoverlapping(src, count);
            }
            out.len += count;
        }
    }
    pending
}

/// Return retired blocks to their bins in the same order as the scalar host.
/// Compact rejected pointers at the end so the host can free just those.
///
/// # Safety
/// Under copy_lock the host transfers the nonempty eligible suffix from
/// hos_nvn_retire. All readers have finished and each prefix is a distinct
/// aligned heap allocation of its recorded class. If the result is k, the
/// host may read only the last k pointers, in reverse order.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_recycle_copies(eligible: *mut Retired, count: usize) -> usize {
    // SAFETY: the array remains exclusively borrowed and disjoint from all copies.
    let entries = unsafe { core::slice::from_raw_parts_mut(eligible, count) };
    let mut remaining = count;
    let mut discard = count;
    while remaining != 0 {
        // Bound time under the shared pool lock to one submission's maximum.
        let first = remaining.saturating_sub(64);
        let mut batch = pool::ReturnBatch::default();
        for i in (first..remaining).rev() {
            let prefix = entries[i].prefix;
            // SAFETY: read the class before transferring this unique allocation.
            let accepted = unsafe {
                let block = core::ptr::NonNull::new_unchecked(prefix.cast());
                batch.put(block, (*prefix).class)
            };
            if !accepted {
                discard -= 1;
                // Only overwrite positions already visited, never a later input.
                entries[discard].prefix = prefix;
            }
        }
        remaining = first;
    }
    count - discard
}

// The C shim releases the previous slot first and adopts a new one afterwards.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_cmd_initialize(cmd: &mut MaybeUninit<Command>) {
    // The guest's inline fast path must always see insufficient space.
    cmd.write(Command { magic: u32::from_le_bytes(*b"CMDB"), inline_cur: u64::MAX, ..Command::default() });
}

/// # Safety
/// The caller has released the slot and can write the validated command's magic.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_finalize(cmd: *mut Command) {
    // SAFETY: leave all other guest bytes alone.
    unsafe { (*cmd).magic = 0 };
}

/// # Safety
/// The caller owns the checked object's callback fields. Both values are opaque
/// guest addresses and are never called or dereferenced by the host.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_callback(cmd: *mut Command, value: u64, data: i32) {
    // SAFETY: the caller checked the span and alignment for either field.
    unsafe {
        if data != 0 {
            (*cmd).callback_data = value;
        } else {
            (*cmd).callback = value;
        }
    }
}

/// # Safety
/// The caller owns the checked command's memory counters.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_memory(cmd: *mut Command, size: u64) {
    // SAFETY: reset physical and guest accounting together. The host segment is independent.
    unsafe {
        (*cmd).game_size = size;
        (*cmd).cmd_used = 0;
        (*cmd).hw_used = 0;
    }
}

/// # Safety
/// The caller owns the checked command and has released copies in the reused range.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_cmd_control(cmd: *mut Command, address: u64, size: u64) {
    // SAFETY: store the guest range without following the address.
    unsafe {
        (*cmd).ctl = address;
        (*cmd).ctl_size = size;
        (*cmd).ctl_used = 0;
    }
}

// Separate direct exports keep the hot getters branchless. Read only the requested
// fields, without borrowing an entire guest object that may be only partly set.
macro_rules! command_query {
    ($name:ident, $cmd:ident => $value:expr) => {
        /// # Safety
        /// The caller checks the command span, alignment and access to the queried fields.
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name($cmd: *const Command) -> u64 {
            // SAFETY: each expression below reads only fields covered by the caller's check.
            unsafe { $value }
        }
    };
}

command_query!(hos_nvn_cmd_get_callback, c => (*c).callback);
command_query!(hos_nvn_cmd_get_data, c => (*c).callback_data);
command_query!(hos_nvn_cmd_is_recording, c => u64::from((*c).recording != 0));
command_query!(hos_nvn_cmd_control_size, c => (*c).ctl_size);
command_query!(hos_nvn_cmd_control_used, c => (*c).ctl_used.min((*c).ctl_size));
command_query!(hos_nvn_cmd_control_free, c => (*c).ctl_size.saturating_sub((*c).ctl_used));
command_query!(hos_nvn_cmd_memory_size, c => (*c).game_size);
command_query!(hos_nvn_cmd_memory_used, c => (*c).hw_used.min((*c).game_size));
command_query!(hos_nvn_cmd_memory_free, c => (*c).game_size.saturating_sub((*c).hw_used));

/// # Safety
/// The recording thread owns the checked command object and a separate aligned
/// header slot. The op is BEGIN or END. Only the counters below are accessed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_boundary(dst: *mut Header, cmd: *mut Command, op: u32) {
    // SAFETY: the caller checked both spans. The guest may have changed unrelated fields.
    unsafe {
        dst.write(Header { op, size: 8 });
        if op == BEGIN {
            (*cmd).rec_start = (*cmd).cmd_used;
            (*cmd).hw_start = (*cmd).hw_used;
        }
        // Neither marker consumes guest command memory.
        (*cmd).cmd_used = (*cmd).cmd_used.wrapping_add(8);
        (*cmd).last_rec = 8;
    }
}

fn copy_size(len: usize, count: usize) -> Option<(usize, u32)> {
    let count = u32::try_from(count).ok()?;
    let serials = (count as usize).checked_mul(size_of::<u64>())?;
    let size = len.checked_add(size_of::<CopyPrefix>())?.checked_add(serials)?;
    (len.is_multiple_of(8) && size <= isize::MAX as usize).then_some((size, count))
}

/// Build one private copy for EndRecording or a deferred resubmission.
/// The caller retains the programs before entry and publishes the copy afterwards.
///
/// # Safety
/// The host allocator returns fresh aligned storage or null. The recording
/// and its counted serials must stay readable through the allocation.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_copy_recording(
    src: *const u8,
    len: usize,
    programs: *const u64,
    count: usize,
    pool_off: i32,
    allocate: pool::Allocate,
) -> *mut u8 {
    let Some((size, count)) = copy_size(len, count) else { return core::ptr::null_mut() };
    // SAFETY: prefix, records and serials fit in a single allocation.
    let (dst, class) = unsafe { pool::acquire(size, pool_off, allocate, c"native NVN: recording copy") };
    if !dst.is_null() {
        // SAFETY: the new block is disjoint from both live input spans.
        unsafe { hos_nvn_flatten(dst, src, len, programs, count, class) };
    }
    dst
}

/// # Safety
/// The host pool provides a fresh aligned block for prefix, records and serials.
/// Inputs are disjoint from it, readable for their respective lengths, and the
/// serial pointer may be null for count zero. The caller owns publication.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_flatten(
    dst: *mut u8,
    src: *const u8,
    len: usize,
    programs: *const u64,
    count: u32,
    class: u32,
) {
    let bytes = size_of::<CopyPrefix>() + len;
    let prefix = CopyPrefix { magic: COPY_MAGIC, bytes: bytes as u64, class, programs: count, queued: 0 };
    // SAFETY: the host checked total size. Copy raw bytes, including any padding,
    // before consumers can see the handle. Replay's byte count excludes serials.
    unsafe {
        dst.cast::<CopyPrefix>().write(prefix);
        dst.add(size_of::<CopyPrefix>()).copy_from_nonoverlapping(src, len);
        if count != 0 {
            dst.add(bytes).cast::<u64>().copy_from_nonoverlapping(programs, count as usize);
        }
    }
}

/// Reserve a control descriptor before publishing a completed recording.
/// The bucket entry is unlinked before the copy can retire. It may occupy
/// spare bytes after the serials without changing the pool class or replay span.
///
/// # Safety
/// The caller owns the checked command's control counters and an unpublished
/// copy from hos_nvn_copy_recording. The host allocator returns fresh aligned
/// storage or null. Only a separate node may be freed when unlinked.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_node(
    cmd: *mut Command,
    copy: *mut u8,
    allocate: pool::Allocate,
) -> *mut RecordingNode {
    // SAFETY: the prefix belongs to this live, exclusively owned allocation.
    let base = unsafe { copy.sub(size_of::<CopyPrefix>()) };
    // SAFETY: copying initializes every field before the handle is published.
    let prefix = unsafe { &*base.cast::<CopyPrefix>() };
    let used = prefix.bytes as usize + prefix.programs as usize * size_of::<u64>();
    let embedded = pool::block_bytes(prefix.class, used).saturating_sub(used) >= size_of::<RecordingNode>();
    // SAFETY: only the control fields are initialized for this operation. Charge
    // the descriptor before any host allocation, including when no mark fits.
    let (control, marked) = unsafe {
        let control = (*cmd).ctl;
        let size = (*cmd).ctl_size;
        let at = (*cmd).ctl_used;
        (*cmd).ctl_used = at.wrapping_add(64);
        let address = if control == 0 { u64::MAX } else { control.wrapping_add(if at < size { at } else { 0 }) };
        (address, control != 0 && (*cmd).ctl_used <= size)
    };
    let node = if embedded {
        // SAFETY: used is eight-byte aligned and leaves room for the entire node.
        unsafe { base.add(used).cast::<RecordingNode>() }
    } else {
        // SAFETY: no pool lock or copy lock is held during host allocation.
        unsafe { allocate(size_of::<RecordingNode>(), c"native NVN: recording node".as_ptr()).cast() }
    };
    if !node.is_null() {
        // SAFETY: either branch provides exclusive storage for one aligned node.
        unsafe {
            node.write(RecordingNode {
                control,
                copy,
                next: core::ptr::null_mut(),
                marked: i32::from(marked),
                embedded: i32::from(embedded),
            });
        }
    }
    node
}

const BUCKETS: usize = 65536;
const SWEEP_SLICE: usize = 2688;
const COPY_MARK: u64 = 0x4b52_414d_5950_4f43;

// Exactly BUCKETS pages still use hash order, including repeated buckets.
// Only wider ranges walk the table in index order.
fn range_buckets(first: u64, last: u64) -> impl Iterator<Item = usize> {
    let pages = last - first + 1;
    (0..pages.min(BUCKETS as u64)).map(move |i| {
        if pages > BUCKETS as u64 { i as usize } else { ((first + i).wrapping_mul(super::HASH) >> 48) as usize }
    })
}

/// Queue releases in traversal order. Return only standalone nodes for the
/// host to free. Embedded nodes stay in the copy until replay passes it.
///
/// # Safety
/// Under exclusive copy_lock, buckets owns disjoint, finite chains. Each node
/// names one live copy with an aligned prefix. The published handle table has
/// cap atomic slots, one writer, live entries and at least one empty slot.
/// The separate retirement array has len initialized entries and capacity
/// slots. On growth the host preserves them and provides at least one more.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_release_range(
    buckets: &mut [*mut RecordingNode; BUCKETS],
    shift: u32,
    lo: u64,
    hi: u64,
    slots: *const AtomicU64,
    cap: usize,
    live: &mut usize,
    out: &mut Releases,
) -> *mut RecordingNode {
    if hi <= lo || !(12..=24).contains(&shift) {
        return core::ptr::null_mut();
    }
    let indices = range_buckets(lo >> shift, (hi - 1) >> shift);
    // SAFETY: the published table stays allocated and readers access it atomically.
    let slots = unsafe { core::slice::from_raw_parts(slots, cap) };
    // SAFETY: the lock covers the whole traversal, including hash collisions.
    unsafe { detach(buckets, indices, slots, live, out, |node| (lo..hi).contains(&node.control)) }
}

/// # Safety
/// As for hos_nvn_release_range.
/// The host supplies the direct guest window. A published control mark in
/// that window is readable until its recording is unlinked.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sweep(
    buckets: &mut [*mut RecordingNode; BUCKETS],
    from: u32,
    base: *const u8,
    end: u64,
    slots: *const AtomicU64,
    cap: usize,
    live: &mut usize,
    out: &mut Releases,
) -> *mut RecordingNode {
    let indices = (0..SWEEP_SLICE).map(|i| (from as usize + i) % BUCKETS);
    // SAFETY: each bucket occurs at most once and the live table remains published.
    let slots = unsafe { core::slice::from_raw_parts(slots, cap) };
    let overwritten = |node: &RecordingNode| {
        // Control addresses are guest offsets, not GPU virtual addresses.
        if node.marked == 0 || end.saturating_sub(node.control) < 16 {
            return false;
        }
        let at = base.wrapping_add(node.control as usize);
        if at.is_null() {
            return false;
        }
        // SAFETY: the entire descriptor mark fits. Neither word needs to be aligned.
        let mark = unsafe { at.cast::<[u64; 2]>().read_unaligned() };
        mark != [COPY_MARK, node.copy.addr() as u64]
    };
    // SAFETY: the locked chains are disjoint and no node is freed by the predicate.
    unsafe { detach(buckets, indices, slots, live, out, overwritten) }
}

/// # Safety
/// As for hos_nvn_release_range. The predicate cannot change the chains.
#[allow(unsafe_code)]
unsafe fn detach(
    buckets: &mut [*mut RecordingNode],
    indices: impl Iterator<Item = usize>,
    slots: &[AtomicU64],
    live: &mut usize,
    out: &mut Releases,
    remove: impl Fn(&RecordingNode) -> bool,
) -> *mut RecordingNode {
    let mut removed = core::ptr::null_mut();
    let mut tail = &mut removed;
    for index in indices {
        let mut head = &mut buckets[index];
        while !head.is_null() {
            let current = *head;
            // SAFETY: the lock protects every node and we visit each link once.
            let node = unsafe { &mut *current };
            if !remove(node) {
                head = &mut node.next;
                continue;
            }
            // SAFETY: the first prefix word is the live marker. Invalidate it before
            // removing the handle, even for a reader that already saw the old slot.
            let prefix = node.copy.cast::<CopyPrefix>().wrapping_sub(1);
            let magic = unsafe { AtomicU64::from_ptr(prefix.cast()) };
            magic.store(0, Ordering::Release);
            if super::handles::remove(slots, node.copy.addr() as u64) {
                *live -= 1;
            }
            *head = node.next;
            // SAFETY: no reference into the old array survives growth. The
            // exclusive writer owns the next slot, even if the buffer moved.
            unsafe {
                if out.len == out.capacity {
                    out.entries = (out.grow)(&raw mut out.capacity);
                }
                out.entries.add(out.len).write(Retired { prefix, after: out.after, owned: 0 });
            }
            out.len += 1;
            if node.embedded == 0 {
                *tail = current;
                tail = &mut node.next;
            }
        }
        if *live == 0 {
            break;
        }
    }
    *tail = core::ptr::null_mut();
    removed
}

#[test]
fn release_pages_keep_hash_order_through_the_last_hashed_page() {
    let indices = range_buckets(0, 65535).collect::<Vec<_>>();
    assert_eq!(indices.len(), BUCKETS);
    assert_eq!(indices[2], 15470);
    assert_eq!(indices[46370], indices[2]);
    assert!(range_buckets(1, 65537).eq(0..BUCKETS));
    let high = (u64::MAX - 1) >> 12;
    assert_eq!(range_buckets(high, high).count(), 1);
}

#[test]
#[allow(unsafe_code)]
fn last_recording_stops_the_full_table_walk() {
    let mut storage = [COPY_MAGIC; 5];
    let copy = storage.as_mut_ptr().cast::<u8>().wrapping_add(size_of::<CopyPrefix>());
    let mut node = RecordingNode { control: 1, copy, next: core::ptr::null_mut(), marked: 0, embedded: 0 };
    let mut buckets = [&raw mut node];
    let handle = copy.addr() as u64;
    let slots = [AtomicU64::new(0), AtomicU64::new(0)];
    slots[(handle.wrapping_mul(super::HASH) >> 24) as usize & 1].store(handle, Ordering::Relaxed);
    let mut live = 1;
    let mut entry = Retired { prefix: core::ptr::null_mut(), after: 0, owned: 1 };
    extern "C" fn no_growth(_: *mut usize) -> *mut Retired {
        unreachable!()
    }
    let mut out = Releases { entries: &raw mut entry, len: 0, capacity: 1, after: 17, grow: no_growth };
    // SAFETY: the aligned prefix and single locked node outlive the detached chain.
    let removed = unsafe { detach(&mut buckets, 0..BUCKETS, &slots, &mut live, &mut out, |_| true) };
    assert_eq!(removed, &raw mut node);
    assert_eq!((out.len, entry.after, entry.owned), (1, 17, 0));
    assert_eq!(entry.prefix.cast::<u64>(), storage.as_mut_ptr());
    assert!(buckets[0].is_null());
    assert_eq!((live, storage[0]), (0, 0));
}

#[test]
fn recording_size_includes_serials_before_the_pointer_limit_check() {
    let limit = isize::MAX as usize & !7;
    assert_eq!(copy_size(16, 2), Some((64, 2)));
    assert_eq!(copy_size(17, 0), None);
    assert_eq!(copy_size(limit - 40, 1), Some((limit, 1)));
    assert_eq!(copy_size(limit - 40, 2), None);
    assert_eq!(copy_size(usize::MAX - 7, 0), None);
    assert_eq!(copy_size(16, u32::MAX as usize + 1), None);
}

#[test]
#[allow(unsafe_code)]
fn held_batches_copy_only_the_used_handles_before_publication() {
    let mut batches = [const { Held { count: -1, handles: [17; 64], copies: u64::MAX } }; 256];
    let pending = AtomicI32::new(254);
    let handles = [81_u64, 82];
    let originals = [0_u64, 0];
    let made = [1, 1];
    for n in [0, 1] {
        // SAFETY: two free slots, disjoint arrays. All handles are copies,
        // so their retired originals cannot be followed.
        unsafe {
            hos_nvn_hold(
                &mut batches,
                &pending,
                4,
                handles.as_ptr(),
                originals.as_ptr(),
                made.as_ptr(),
                n,
                SUBMITTING | 3,
            );
        }
        assert_eq!(pending.load(Ordering::Acquire), 255 + n as i32);
    }
    let empty = &batches[254];
    assert_eq!((empty.count, empty.copies, empty.handles[0]), (0, 0, 17));
    let one = &batches[255];
    assert_eq!((one.count, one.copies, one.handles[0], one.handles[1]), (1, 1, 81, 17));
}

#[test]
#[allow(unsafe_code)]
fn publication_ignores_retired_originals_and_reports_both_end_bits() {
    let token = SUBMITTING | 19;
    let mut original = CopyPrefix { magic: COPY_MAGIC, bytes: 32, class: 0, programs: 0, queued: token };
    let mut handles = [0; 64];
    let mut made = [-1; 64];
    made[0] = 1;
    made[1] = 2;
    made[2] = 0;
    made[63] = 1;
    handles[2] = (&raw mut original).wrapping_add(1).expose_provenance() as u64;
    // SAFETY: only entry 2 holds a claim. Retired entries have no accessible
    // prefix, including the unheld in-place rewrite at entry 1.
    let copies = unsafe { hos_nvn_publish_marks(handles.as_ptr(), made.as_ptr(), 64, token, 25) };
    assert_eq!(copies, 1 | (1 << 63));
    assert_eq!(original.queued, 25);
}

#[test]
fn queue_marks_respect_flush_history_and_pending_submissions() {
    let generation = AtomicU64::new(70);
    let ring = core::array::from_fn(|i| AtomicU64::new(if i < 6 { 164 + i as u64 } else { 100 + i as u64 }));
    let position = |mark| hos_nvn_mark_position(mark, &generation, &ring);
    assert_eq!(position(0), 0);
    assert_eq!(position(17), 17);
    assert_eq!(position(SUBMITTING | 7), u64::MAX);
    assert_eq!(position(HELD | 1), 106);
    assert_eq!(position(HELD | 6), 106);
    assert_eq!(position(HELD | 69), 169);
    assert_eq!(position(HELD | 70), u64::MAX);
}
