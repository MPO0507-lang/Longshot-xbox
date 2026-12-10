//! What host/nn_os_sync.c calls (host/nn_os_sync_native.h declares these): one function a nn::os call, each given the
//! guest address of the object and, where the kind has an owner, the calling thread (its `HosThread`'s address).
//! The host has run its virtual cores' checkpoint before each, and tells its multi-wait of a change after.

use crate::prim;
use crate::table::{self, Kind};
use std::sync::atomic::AtomicU32;

/// [`hos_sync_mutex_lock`]'s answer: the first attempt found the mutex owned by another thread.
pub const HOS_SYNC_WAITED: u32 = 1;
/// [`hos_sync_mutex_lock`]'s and [`hos_sync_mutex_unlock`]'s answer: the mutex's number was written to its guest
/// word, whose page the host then marks written.
pub const HOS_SYNC_WROTE: u32 = 2;

/// The host's switches for the run ([`crate::NO_HANDOFF`] ...), before the first object is made.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_configure(flags: u32) {
    crate::configure(flags);
}

/// InitializeMutex, InitializeConditionVariable, InitializeReaderWriterLock: `key`'s object as new, of `kind`
/// (host/nn_os_sync.c's `K_MUTEX`, `K_COND`, `K_RWLOCK`).
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_init(key: u64, kind: u32) {
    if let Some(kind) = Kind::of(kind) {
        table::fresh(key, kind);
    }
}

/// Every Finalize: `key`'s object dead.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_drop(key: u64) {
    table::kill(key);
}

/// The guest word a mutex's number is kept in, when the host could reach it.
///
/// # Safety
/// `word` is null, or a 4-byte aligned `uint32_t` in committed guest memory that stays so for the call.
unsafe fn guest_word<'a>(word: *mut u32) -> Option<&'a AtomicU32> {
    // SAFETY: not null, aligned and readable and writable for the call (the caller's contract); the game's threads
    // read and write guest memory at any time, so it is only ever touched as an atomic.
    (!word.is_null()).then(|| unsafe { AtomicU32::from_ptr(word) })
}

/// LockMutex: recursive for `me`. `word`: the mutex's guest word, or null. Answers [`HOS_SYNC_WAITED`] and
/// [`HOS_SYNC_WROTE`]; `lr` is the guest caller, for the scheduling trace.
///
/// # Safety
/// `word` is null, or a 4-byte aligned `uint32_t` in committed guest memory that stays so for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hos_sync_mutex_lock(key: u64, word: *mut u32, me: u64, lr: u64) -> u32 {
    // SAFETY: the caller's contract is this function's.
    let (m, wrote) = table::mutex(key, unsafe { guest_word(word) });
    let waited = prim::mutex_lock(m, me, lr);
    (u32::from(waited) * HOS_SYNC_WAITED) | (u32::from(wrote) * HOS_SYNC_WROTE)
}

/// UnlockMutex; answers [`HOS_SYNC_WROTE`].
///
/// # Safety
/// `word` is null, or a 4-byte aligned `uint32_t` in committed guest memory that stays so for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hos_sync_mutex_unlock(key: u64, word: *mut u32, me: u64) -> u32 {
    // SAFETY: the caller's contract is this function's.
    let (m, wrote) = table::mutex(key, unsafe { guest_word(word) });
    prim::mutex_unlock(m, me);
    u32::from(wrote) * HOS_SYNC_WROTE
}

/// TryLockMutex: 1 when `me` has it.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_mutex_try_lock(key: u64, me: u64) -> i32 {
    i32::from(prim::mutex_try_lock(table::obj(key, Kind::Mutex), me))
}

/// IsMutexLockedByCurrentThread.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_mutex_held(key: u64, me: u64) -> i32 {
    i32::from(prim::mutex_held(table::obj(key, Kind::Mutex), me))
}

/// SignalConditionVariable.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_cv_signal(key: u64) {
    prim::cv_signal(table::obj(key, Kind::Cond));
}

/// BroadcastConditionVariable.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_cv_broadcast(key: u64) {
    prim::cv_broadcast(table::obj(key, Kind::Cond));
}

/// WaitConditionVariable (`timeout_ns` under 0) and TimedWaitConditionVariable with the mutex at `mutex`, which `me`
/// holds: 0 when the time ran out with no signal, else 1.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_cv_wait(key: u64, mutex: u64, me: u64, timeout_ns: i64) -> i32 {
    i32::from(prim::cv_wait(table::obj(key, Kind::Cond), table::obj(mutex, Kind::Mutex), me, timeout_ns))
}

/// InitializeEvent and the like: `key`'s event as new.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_event_init(key: u64, signaled: i32, auto_clear: i32) {
    prim::event_init(table::fresh(key, Kind::Event), signaled != 0, auto_clear != 0);
}

/// SignalEvent: 1 when it was not signaled before (the host then pokes its multi-wait).
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_event_signal(key: u64) -> i32 {
    i32::from(prim::event_signal(table::obj(key, Kind::Event)))
}

/// ClearEvent.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_event_clear(key: u64) {
    prim::event_clear(table::obj(key, Kind::Event));
}

/// WaitEvent (`timeout_ns` 0), TimedWaitEvent (over 0), TryWaitEvent (`try_only`): 1 when it was ready.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_event_wait(key: u64, timeout_ns: i64, try_only: i32) -> i32 {
    i32::from(prim::event_wait(table::obj(key, Kind::Event), timeout_ns, try_only != 0))
}

/// WaitAny's poll of an event: 1 when ready, an auto-clear one's signal claimed.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_event_peek(key: u64) -> i32 {
    i32::from(prim::event_peek(table::obj(key, Kind::Event)))
}

/// InitializeSemaphore: `key`'s semaphore as new, its count and its maximum (0: none).
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_sema_init(key: u64, initial: i32, max: i32) {
    prim::sema_init(table::fresh(key, Kind::Sema), initial, max);
}

/// AcquireSemaphore.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_sema_acquire(key: u64) {
    prim::sema_acquire(table::obj(key, Kind::Sema));
}

/// TimedAcquireSemaphore, and TryAcquireSemaphore with `ns` 0 or less: 1 when it got one.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_sema_acquire_for(key: u64, ns: i64) -> i32 {
    i32::from(prim::sema_acquire_for(table::obj(key, Kind::Sema), ns))
}

/// ReleaseSemaphore: `n` more (the host then pokes its multi-wait).
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_sema_release(key: u64, n: i32) {
    prim::sema_release(table::obj(key, Kind::Sema), n);
}

/// WaitAny's poll of a semaphore: 1 when its count is over 0.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_sema_ready(key: u64) -> i32 {
    i32::from(prim::sema_ready(table::obj(key, Kind::Sema)))
}

/// AcquireReadLock, and TryAcquireReadLock with `try_only`: 1 when `me` has it.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_rw_read(key: u64, me: u64, try_only: i32) -> i32 {
    i32::from(prim::rw_read(table::obj(key, Kind::RwLock), me, try_only != 0))
}

/// ReleaseReadLock.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_rw_unread(key: u64) {
    prim::rw_unread(table::obj(key, Kind::RwLock));
}

/// AcquireWriteLock, and TryAcquireWriteLock with `try_only`: 1 when `me` has it.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_rw_write(key: u64, me: u64, try_only: i32) -> i32 {
    i32::from(prim::rw_write(table::obj(key, Kind::RwLock), me, try_only != 0))
}

/// ReleaseWriteLock.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_rw_unwrite(key: u64, me: u64) {
    prim::rw_unwrite(table::obj(key, Kind::RwLock), me);
}

/// IsWriteLockHeldByCurrentThread.
#[unsafe(no_mangle)]
pub extern "C" fn hos_sync_rw_write_held(key: u64, me: u64) -> i32 {
    i32::from(prim::rw_write_held(table::obj(key, Kind::RwLock), me))
}
