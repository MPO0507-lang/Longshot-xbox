//! What a wait asks of the host (host/hos.h): the virtual cores, the scheduling trace, the thread's spin, and the log
//! line of a mutex wait that does not end. The crate's own tests run with stand-ins.

/// `HOS_CHAIN`'s kinds (host/hos.h `HOS_CHAIN_*`).
#[derive(Clone, Copy)]
pub(crate) enum Chain {
    /// A wait that blocks begins.
    Wait = 1,
    /// It ends.
    Woke = 2,
    /// A signal that can end one.
    Signal = 3,
}

#[cfg(not(test))]
unsafe extern "C" {
    /// The calling thread's spin before a wait sleeps, in nanoseconds (host/hos_thread.c).
    fn hos_spin_ns() -> i64;
    /// A lock of the guest mutex `key` has waited 10 s: the log line naming the waiter and the holder `owner`
    /// (host/nn_os_sync_native.h).
    fn hos_sync_native_stuck(key: u64, owner: u64, waiters: u32);
    /// A mutex's number was stored in its guest word `word`: its page marked written (host/nn_os_sync_native_hle.h).
    fn hos_sync_native_wrote(word: *mut u32);
}

/// The calling guest thread gives its virtual core up for a sleep: `true` when it held one.
pub(crate) fn vcore_away() -> bool {
    host_sys::sched::vcore_away()
}

/// It takes one back (this may wait).
pub(crate) fn vcore_back() {
    host_sys::sched::vcore_back();
}

/// An event of the scheduling trace, with the guest caller `lr` (0: the calling context's); one load unless
/// `HOS_CHAIN` records.
pub(crate) fn chain(kind: Chain, key: u64, lr: u64) {
    #[cfg(not(test))]
    {
        use core::sync::atomic::Ordering::Relaxed;
        // SAFETY: the host's int flag, read atomically.
        if unsafe { host_sys::ffi::hos_chain_on.load(Relaxed) } != 0 {
            // SAFETY: a value call.
            unsafe { host_sys::ffi::hos_chain_note(kind as i32, key, lr) };
        }
    }
    #[cfg(test)]
    let _ = (kind, key, lr);
}

/// The calling thread's spin before a wait sleeps, in nanoseconds; 0 or less: none.
pub(crate) fn spin_ns() -> i64 {
    #[cfg(not(test))]
    {
        // SAFETY: a call on the calling thread's own state.
        unsafe { hos_spin_ns() }
    }
    #[cfg(test)]
    {
        20_000
    }
}

/// A lock of the mutex `key` has waited 10 s for `owner` (called with the mutex's lock held, so the holder cannot
/// unlock, end and be freed while its name is read).
pub(crate) fn stuck(key: u64, owner: u64, waiters: u32) {
    #[cfg(not(test))]
    // SAFETY: value arguments; `owner` is a thread the mutex's lock keeps alive for the call, or 0.
    unsafe {
        hos_sync_native_stuck(key, owner, waiters);
    }
    #[cfg(test)]
    let _ = (key, owner, waiters);
}

/// A mutex's number was just stored in its guest word: the host marks the page written (`HOS_WRITTEN`), now, the
/// store made and the mutex not yet waited for, so a capture of the page taken during that wait has the mark.
pub(crate) fn wrote(word: &std::sync::atomic::AtomicU32) {
    #[cfg(not(test))]
    // SAFETY: the word is in committed guest memory for the call (the lookup's contract).
    unsafe {
        hos_sync_native_wrote(word.as_ptr());
    }
    #[cfg(test)]
    testing::MARKS.lock().unwrap_or_else(|e| e.into_inner()).push(word.as_ptr() as usize);
}

#[cfg(test)]
pub(crate) mod testing {
    /// Every word marked so far, by its address.
    pub(super) static MARKS: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

    /// A word a test has just made: the marks of an earlier word that had its address (the allocator's reuse, or a
    /// stack's) are not its own.
    pub(crate) fn fresh(word: &std::sync::atomic::AtomicU32) {
        let at = word.as_ptr() as usize;
        MARKS.lock().unwrap_or_else(|e| e.into_inner()).retain(|w| *w != at);
    }

    /// How many times `word` was marked written.
    pub(crate) fn marks(word: &std::sync::atomic::AtomicU32) -> usize {
        let at = word.as_ptr() as usize;
        MARKS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|w| **w == at).count()
    }
}
