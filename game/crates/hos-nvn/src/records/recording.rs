//! Boundaries of a recording and the flat copy handed to replay.

use super::{Header, hos_nvn_resolve_deferred};
use core::ffi::c_void;
use core::mem::{MaybeUninit, offset_of};
use core::sync::atomic::{AtomicI32, AtomicU64, Ordering};

const BEGIN: u32 = 2;
const COPY_MAGIC: u64 = 0x59504f43444d43;

// The guest object contains counters and a host slot number, never a segment pointer.
#[repr(C)]
#[derive(Default)]
struct Command {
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

#[repr(C)]
struct CopyPrefix {
    magic: u64,
    bytes: u64,
    class: u32,
    programs: u32,
    queued: u64,
}

#[repr(C)]
struct Retired {
    prefix: *mut CopyPrefix,
    after: u64,
    owned: i32,
}

const _: () = {
    assert!(size_of::<Command>() == 144 && offset_of!(Command, cmd_used) == 96);
    assert!(offset_of!(Command, callback) == 48 && offset_of!(Command, ctl) == 72);
    assert!(offset_of!(Command, rec_start) == 112 && offset_of!(Command, hw_start) == 136);
    assert!(size_of::<CopyPrefix>() == 32 && offset_of!(CopyPrefix, queued) == 24);
    assert!(size_of::<Retired>() == 24 && offset_of!(Retired, owned) == 16);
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
/// The caller keeps this aligned mark live through publication. Retirement
/// may free it immediately afterwards, even before returning to the caller.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_publish_mark(mark: *mut u64, token: u64, to: u64) {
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
/// The caller holds copy_lock over the n retired entries and keeps each prefix
/// alive until the call returns. Only the aligned queue mark can change concurrently.
/// The host drains the eligible suffix from the end, in the original swap-remove order.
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
) -> usize {
    *first = u64::MAX;
    *first_owned = u64::MAX;
    if n == 0 {
        return 0;
    }
    // SAFETY: the writer lock excludes both growth and concurrent iteration.
    let entries = unsafe { core::slice::from_raw_parts_mut(dead, n) };
    let mut pending = n;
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
    pending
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
