//! The objects' rules, single-threaded and under contention. The tests run at once in one process and share the table
//! and the cache, as the game's threads do: each takes its own range of guest addresses.

use crate::ffi::*;
use crate::hooks::testing::{fresh, marks};
use crate::table::{self, Kind, testing};
use std::cell::RefCell;
use std::sync::atomic::Ordering::{Relaxed, SeqCst};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64};
use std::sync::{Arc, Barrier, RwLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// A range of 16 MiB of guest addresses no other test uses.
fn keys() -> u64 {
    CACHE_HELD.with_borrow_mut(|held| {
        if held.is_none() {
            *held = Some(Box::new(CACHE_TESTS.read().unwrap_or_else(|e| e.into_inner())));
        }
    });
    static NEXT: AtomicU64 = AtomicU64::new(0x10_0000_0000);
    NEXT.fetch_add(0x100_0000, Relaxed)
}

/// The lookup cache is the process's, and any test's new object may evict another's entry. A test that asserts an
/// address is in the cache holds this alone (`alone_in_the_cache`, its first line); every other test shares it, from
/// its first `keys()` until its thread ends or its next test begins.
static CACHE_TESTS: RwLock<()> = RwLock::new(());

thread_local! {
    /// The calling thread's hold of `CACHE_TESTS`, shared or alone.
    static CACHE_HELD: RefCell<Option<Box<dyn std::any::Any>>> = const { RefCell::new(None) };
}

/// No other test makes an object until the calling test's thread ends: what it puts in the cache stays there.
fn alone_in_the_cache() {
    CACHE_HELD.with_borrow_mut(|held| {
        *held = None; // (a shared hold an earlier test left on this thread, were the tests run on one)
        *held = Some(Box::new(CACHE_TESTS.write().unwrap_or_else(|e| e.into_inner())));
    });
}

/// Held by the tests that move the graves' clock and the one that needs a tombstone to keep its address meanwhile.
static GRAVES: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn graves() -> std::sync::MutexGuard<'static, ()> {
    GRAVES.lock().unwrap_or_else(|e| e.into_inner())
}

fn lock(key: u64, me: u64) -> i32 {
    // SAFETY: no guest word.
    unsafe { hos_sync_mutex_lock(key, std::ptr::null_mut(), 0, me, 0) }
}

fn unlock(key: u64, me: u64) {
    // SAFETY: no guest word.
    unsafe { hos_sync_mutex_unlock(key, std::ptr::null_mut(), 0, me) };
}

/// LockMutex and UnlockMutex with the mutex's guest word, in `HOS_MUTEX_GUEST_ID`'s `mode` (1 or 2).
fn lock_word(key: u64, word: &AtomicU32, mode: i32, me: u64) -> i32 {
    // SAFETY: the word is the test's own, alive for the call.
    unsafe { hos_sync_mutex_lock(key, word.as_ptr(), mode, me, 0) }
}

fn unlock_word(key: u64, word: &AtomicU32, mode: i32, me: u64) {
    // SAFETY: the word is the test's own, alive for the call.
    unsafe { hos_sync_mutex_unlock(key, word.as_ptr(), mode, me) };
}

/// `f` on `n` threads, each given its number from 1 (a thread's name to the mutexes), all started together.
fn threads(n: u64, f: impl Fn(u64) + Send + Sync + 'static) {
    let f = Arc::new(f);
    let start = Arc::new(Barrier::new(n as usize));
    let all: Vec<_> = (1..=n)
        .map(|me| {
            let (f, start) = (f.clone(), start.clone());
            thread::spawn(move || {
                start.wait();
                f(me);
            })
        })
        .collect();
    for t in all {
        t.join().expect("a test thread panicked");
    }
}

/// Waits (at most 10 s) until `done`.
fn until(done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < end, "still waiting after 10 s");
        thread::yield_now();
    }
}

// ---- mutex -----------------------------------------------------------------------------------------------------------
#[test]
fn mutex_is_recursive_for_its_owner_and_closed_to_others() {
    let m = keys();
    hos_sync_init(m, Kind::Mutex as u32);
    assert_eq!(hos_sync_mutex_held(m, 1), 0);
    assert_eq!(lock(m, 1), 0);
    assert_eq!(lock(m, 1), 0);
    assert_eq!(hos_sync_mutex_try_lock(m, 1), 1);
    assert_eq!(hos_sync_mutex_held(m, 1), 1);
    assert_eq!(hos_sync_mutex_held(m, 2), 0);
    assert_eq!(hos_sync_mutex_try_lock(m, 2), 0);
    unlock(m, 2); // (not the owner: nothing)
    unlock(m, 1);
    unlock(m, 1);
    assert_eq!(hos_sync_mutex_try_lock(m, 2), 0, "held once more");
    unlock(m, 1);
    assert_eq!(hos_sync_mutex_held(m, 1), 0);
    assert_eq!(hos_sync_mutex_try_lock(m, 2), 1);
    unlock(m, 2);
}

#[test]
fn mutex_made_on_first_use() {
    let m = keys();
    assert_eq!(hos_sync_mutex_try_lock(m, 1), 1);
    assert_eq!(hos_sync_mutex_try_lock(m, 2), 0);
    unlock(m, 1);
}

#[test]
fn mutex_lock_says_when_it_waited_for_another_owner() {
    let m = keys();
    assert_eq!(lock(m, 1), 0);
    let waiter = thread::spawn(move || {
        let said = lock(m, 2);
        unlock(m, 2);
        said
    });
    until(|| table::obj(m, Kind::Mutex).waiters.load(SeqCst) == 1);
    unlock(m, 1);
    assert_eq!(waiter.join().unwrap(), 1);
}

#[test]
fn mutex_excludes_across_eight_threads() {
    const ROUNDS: u64 = 20_000;
    let m = keys();
    let inside = Arc::new(AtomicU32::new(0));
    let total = Arc::new(AtomicU64::new(0));
    let (i, t) = (inside.clone(), total.clone());
    threads(8, move |me| {
        for round in 0..ROUNDS {
            // (a lock, a try, a recursive lock in turn)
            if round % 3 == 1 {
                while hos_sync_mutex_try_lock(m, me) == 0 {
                    thread::yield_now();
                }
            } else {
                lock(m, me);
            }
            if round % 3 == 2 {
                lock(m, me);
                unlock(m, me);
            }
            assert_eq!(i.fetch_add(1, SeqCst), 0, "two threads in the mutex");
            // (not an atomic add: a second thread inside would lose one)
            t.store(t.load(Relaxed) + 1, Relaxed);
            i.fetch_sub(1, SeqCst);
            unlock(m, me);
        }
    });
    assert_eq!(total.load(Relaxed), 8 * ROUNDS);
    let o = table::obj(m, Kind::Mutex);
    assert_eq!((o.owner.load(SeqCst), o.waiters.load(SeqCst)), (0, 0));
}

#[test]
fn mutex_number_is_kept_in_its_guest_word() {
    let m = keys();
    let word = AtomicU32::new(0xdead_beef); // (the game's bytes: never taken for a number)
    fresh(&word);
    lock_word(m, &word, 2, 1);
    let o = table::obj(m, Kind::Mutex);
    assert_eq!((word.load(Relaxed), marks(&word)), (o.id(), 1), "written, and its page marked");
    unlock_word(m, &word, 2, 1);
    assert_eq!(marks(&word), 1, "the word names the mutex now: not written again");
    // (another mutex's number in the word: checked against the address, not taken)
    let other = keys();
    lock(other, 2);
    word.store(table::obj(other, Kind::Mutex).id(), Relaxed);
    lock_word(m, &word, 2, 1);
    assert_eq!((word.load(Relaxed), marks(&word)), (o.id(), 2));
    assert_eq!(o.owner.load(SeqCst), 1);
    assert_eq!(table::obj(other, Kind::Mutex).owner.load(SeqCst), 2);
    // (finalized: the number no longer names a mutex of that address)
    hos_sync_drop(m);
    lock_word(m, &word, 2, 3);
    assert_eq!(table::obj(m, Kind::Mutex).owner.load(SeqCst), 3, "the mutex made again, not the dead one's state");
}

/// The page of a guest word the lookup writes is marked before the lock waits for the mutex's owner: a capture of
/// the page taken during that wait must see the mark (host/nn_os_sync.c's obj_by_word marks at its store too).
#[test]
fn mutex_guest_word_is_marked_before_the_lock_waits() {
    for mode in [1, 2] {
        let m = keys();
        let word = Arc::new(AtomicU32::new(0));
        fresh(&word);
        assert_eq!(lock(m, 1), 0); // (no word yet: the next lock is its first write)
        let w = word.clone();
        let waiter = thread::spawn(move || {
            let waited = lock_word(m, &w, mode, 2);
            unlock_word(m, &w, mode, 2);
            waited
        });
        let o = table::obj(m, Kind::Mutex);
        until(|| o.waiters.load(SeqCst) == 1);
        assert_eq!(o.owner.load(SeqCst), 1, "the waiter is asleep behind the owner");
        assert_eq!((word.load(Relaxed), marks(&word)), (o.id(), 1), "mode {mode}: stored and marked while it waits");
        unlock(m, 1);
        assert_eq!(waiter.join().unwrap(), 1);
        assert_eq!(marks(&word), 1);
    }
}

/// `HOS_MUTEX_GUEST_ID`'s two orders: =2 asks the guest word before the cache, =1 the cache before the word. A word
/// that names the mutex answers a =2 lookup with the cache left as it was; a =1 lookup misses the cache first, takes
/// the word's object and puts it in the cache, and a =1 hit still sets a word that differs.
#[test]
fn mutex_lookup_order_follows_the_guest_word_mode() {
    alone_in_the_cache();
    let m = keys();
    let word = AtomicU32::new(0);
    fresh(&word);
    lock_word(m, &word, 2, 1);
    unlock_word(m, &word, 2, 1);
    let o = table::obj(m, Kind::Mutex);
    assert_eq!((word.load(Relaxed), marks(&word)), (o.id(), 1));
    // (=2: the word first)
    testing::uncache(m);
    lock_word(m, &word, 2, 1);
    unlock_word(m, &word, 2, 1);
    assert!(!testing::cached(m, Kind::Mutex), "=2: the word answered, the cache was not asked");
    assert_eq!(marks(&word), 1);
    // (=1: the cache first, the word where it misses)
    lock_word(m, &word, 1, 1);
    assert!(testing::cached(m, Kind::Mutex), "=1: the cache was asked first, missed, and has the word's object now");
    assert_eq!((o.owner.load(SeqCst), marks(&word)), (1, 1), "the word's object, and the word as it was");
    unlock_word(m, &word, 1, 1);
    // (=1, a hit: the word is read after it all the same, and set where it differs; =2 leaves a hit's word alone
    // only because the word itself answered)
    word.store(0, Relaxed);
    lock_word(m, &word, 1, 2);
    assert_eq!((word.load(Relaxed), marks(&word), o.owner.load(SeqCst)), (o.id(), 2, 2));
    unlock_word(m, &word, 1, 2);
    // (=1 and a word that names another address's mutex, the cache empty: not taken, as with =2)
    let other = keys();
    lock(other, 3);
    word.store(table::obj(other, Kind::Mutex).id(), Relaxed);
    testing::uncache(m);
    lock_word(m, &word, 1, 2);
    assert_eq!((word.load(Relaxed), marks(&word), o.owner.load(SeqCst)), (o.id(), 3, 2));
    assert_eq!(table::obj(other, Kind::Mutex).owner.load(SeqCst), 3);
}

// ---- condition variable ----------------------------------------------------------------------------------------------
#[test]
fn cv_signal_with_no_waiter_changes_nothing() {
    let cv = keys();
    hos_sync_cv_signal(cv);
    hos_sync_cv_broadcast(cv);
    let m = cv + 0x100;
    lock(m, 1);
    let start = Instant::now();
    assert_eq!(hos_sync_cv_wait(cv, m, 1, 30_000_000), 0, "an earlier signal is not kept for a later wait");
    assert!(start.elapsed() >= Duration::from_millis(29));
    unlock(m, 1);
}

#[test]
fn cv_timed_wait_gives_the_mutex_back_with_its_count() {
    let cv = keys();
    let m = cv + 0x100;
    lock(m, 1);
    lock(m, 1);
    assert_eq!(hos_sync_cv_wait(cv, m, 1, 0), 0, "no time: out at once");
    assert_eq!(hos_sync_cv_wait(cv, m, 1, 5_000_000), 0);
    let o = table::obj(m, Kind::Mutex);
    assert_eq!((o.owner.load(SeqCst), o.count.load(Relaxed)), (1, 2));
    assert_eq!(table::obj(cv, Kind::Cond).cv_waiting.load(SeqCst), 0, "every waiter counted out");
    unlock(m, 1);
    unlock(m, 1);
    assert_eq!(hos_sync_mutex_try_lock(m, 2), 1);
}

#[test]
fn cv_wait_releases_the_mutex_and_a_signal_ends_it() {
    let cv = keys();
    let m = cv + 0x100;
    let ready = Arc::new(AtomicBool::new(false));
    let r = ready.clone();
    let waiter = thread::spawn(move || {
        lock(m, 2);
        while !r.load(SeqCst) {
            assert_eq!(hos_sync_cv_wait(cv, m, 2, -1), 1);
        }
        unlock(m, 2);
    });
    until(|| table::obj(cv, Kind::Cond).cv_waiting.load(SeqCst) == 1);
    lock(m, 1); // (the waiter gave it back)
    ready.store(true, SeqCst);
    hos_sync_cv_signal(cv);
    unlock(m, 1);
    waiter.join().unwrap();
}

/// Producers and consumers over one mutex and two condition variables: every item made is taken, whatever the order
/// of the signals and the waits (a lost wake-up would leave a consumer asleep with items left: the test would hang).
#[test]
fn cv_loses_no_wakeup_between_eight_threads() {
    const ITEMS: i32 = 5_000;
    let base = keys();
    let (m, not_empty, not_full) = (base, base + 0x100, base + 0x200);
    let queued = Arc::new(AtomicI32::new(0));
    let taken = Arc::new(AtomicI32::new(0));
    let (q, t) = (queued.clone(), taken.clone());
    threads(8, move |me| {
        for _ in 0..ITEMS {
            lock(m, me);
            if me % 2 == 0 {
                while q.load(Relaxed) == 4 {
                    hos_sync_cv_wait(not_full, m, me, -1);
                }
                q.store(q.load(Relaxed) + 1, Relaxed);
                hos_sync_cv_signal(not_empty);
            } else {
                while q.load(Relaxed) == 0 {
                    // (timed and untimed in turn: a timeout only looks again)
                    hos_sync_cv_wait(not_empty, m, me, if me == 1 { 2_000_000 } else { -1 });
                }
                q.store(q.load(Relaxed) - 1, Relaxed);
                t.fetch_add(1, Relaxed);
                hos_sync_cv_signal(not_full);
            }
            unlock(m, me);
        }
    });
    assert_eq!((queued.load(Relaxed), taken.load(Relaxed)), (0, 4 * ITEMS));
    for cv in [not_empty, not_full] {
        assert_eq!(table::obj(cv, Kind::Cond).cv_waiting.load(SeqCst), 0);
    }
    assert_eq!(table::obj(m, Kind::Mutex).reserved.load(SeqCst), 0, "every reservation taken or given back");
}

#[test]
fn cv_broadcast_wakes_every_waiter() {
    let cv = keys();
    let m = cv + 0x100;
    let go = Arc::new(AtomicBool::new(false));
    let woken = Arc::new(AtomicU32::new(0));
    let (g, w) = (go.clone(), woken.clone());
    let waiters = thread::spawn(move || {
        threads(8, move |me| {
            lock(m, me);
            while !g.load(SeqCst) {
                hos_sync_cv_wait(cv, m, me, -1);
            }
            w.fetch_add(1, SeqCst);
            unlock(m, me);
        });
    });
    until(|| table::obj(cv, Kind::Cond).cv_waiting.load(SeqCst) == 8);
    lock(m, 9);
    go.store(true, SeqCst);
    hos_sync_cv_broadcast(cv);
    unlock(m, 9);
    waiters.join().unwrap();
    assert_eq!(woken.load(SeqCst), 8);
    assert_eq!(table::obj(m, Kind::Mutex).reserved.load(SeqCst), 0);
}

/// Horizon hands the mutex to the waiter a signal wakes: the signaller that unlocks and locks again at once does not
/// get it back first.
#[test]
fn cv_signal_reserves_the_mutex_for_the_waiter_it_wakes() {
    let cv = keys();
    let m = cv + 0x100;
    let has_it = Arc::new(AtomicBool::new(false));
    let (release, released) = mpsc::channel::<()>();
    let h = has_it.clone();
    let waiter = thread::spawn(move || {
        lock(m, 2);
        hos_sync_cv_wait(cv, m, 2, -1);
        h.store(true, SeqCst);
        released.recv().unwrap();
        unlock(m, 2);
    });
    until(|| table::obj(cv, Kind::Cond).cv_waiting.load(SeqCst) == 1);
    lock(m, 1);
    hos_sync_cv_signal(cv);
    unlock(m, 1);
    while !has_it.load(SeqCst) {
        assert_eq!(hos_sync_mutex_try_lock(m, 1), 0, "the signaller took the mutex owed to the waiter");
    }
    release.send(()).unwrap();
    waiter.join().unwrap();
    assert_eq!(hos_sync_mutex_try_lock(m, 1), 1);
    unlock(m, 1);
}

// ---- events ----------------------------------------------------------------------------------------------------------
#[test]
fn manual_event_stays_signaled_until_cleared() {
    let e = keys();
    hos_sync_event_init(e, 0, 0);
    assert_eq!(hos_sync_event_wait(e, 0, 1), 0);
    assert_eq!(hos_sync_event_signal(e), 1);
    assert_eq!(hos_sync_event_signal(e), 0, "signaled already: nothing changed");
    assert_eq!(hos_sync_event_wait(e, 0, 0), 1);
    assert_eq!(hos_sync_event_wait(e, 0, 1), 1);
    assert_eq!(hos_sync_event_peek(e), 1);
    hos_sync_event_clear(e);
    assert_eq!(hos_sync_event_wait(e, 0, 1), 0);
    hos_sync_event_init(e, 1, 0);
    assert_eq!(hos_sync_event_wait(e, 0, 1), 1, "initialized signaled");
}

#[test]
fn auto_clear_event_is_claimed_once() {
    let e = keys();
    hos_sync_event_init(e, 1, 1);
    assert_eq!(hos_sync_event_wait(e, 0, 0), 1);
    assert_eq!(hos_sync_event_wait(e, 0, 1), 0, "the wait cleared it");
    assert_eq!(hos_sync_event_signal(e), 1);
    assert_eq!(hos_sync_event_peek(e), 1);
    assert_eq!(hos_sync_event_peek(e), 0);
    hos_sync_event_signal(e);
    hos_sync_event_clear(e);
    assert_eq!(hos_sync_event_wait(e, 0, 1), 0);
}

#[test]
fn event_timed_wait_runs_out_and_a_signal_ends_a_wait() {
    let e = keys();
    hos_sync_event_init(e, 0, 1);
    let start = Instant::now();
    assert_eq!(hos_sync_event_wait(e, 30_000_000, 0), 0);
    assert!(start.elapsed() >= Duration::from_millis(29));
    assert_eq!(table::obj(e, Kind::Event).waiters.load(SeqCst), 0);
    let waiter = thread::spawn(move || (hos_sync_event_wait(e, 0, 0), hos_sync_event_wait(e, 10_000_000_000, 0)));
    until(|| table::obj(e, Kind::Event).waiters.load(SeqCst) == 1);
    hos_sync_event_signal(e);
    until(|| hos_sync_event_signal(e) == 1); // (the second wait's: once the first claimed its own)
    assert_eq!(waiter.join().unwrap(), (1, 1));
    assert_eq!(hos_sync_event_wait(e, i64::MAX, 1), 0, "a try with a huge time does not wait");
}

/// Eight threads wait on one auto-clear event: each signal wakes exactly one wait, and none is lost.
#[test]
fn auto_clear_event_gives_each_signal_to_one_of_eight_waiters() {
    const SIGNALS: u32 = 2_000;
    let base = keys();
    let (e, ack) = (base, base + 0x100);
    hos_sync_event_init(e, 0, 1);
    hos_sync_sema_init(ack, 0, 0);
    let stop = Arc::new(AtomicBool::new(false));
    let claimed = Arc::new(AtomicU32::new(0));
    let (s, c) = (stop.clone(), claimed.clone());
    let waiters = thread::spawn(move || {
        threads(8, move |me| {
            loop {
                // (untimed and timed waits in turn)
                if hos_sync_event_wait(e, if me % 2 == 0 { 0 } else { 1_000_000 }, 0) == 0 {
                    continue;
                }
                if s.load(SeqCst) {
                    hos_sync_event_signal(e); // (the stop goes on to the next)
                    return;
                }
                c.fetch_add(1, SeqCst);
                hos_sync_sema_release(ack, 1);
            }
        });
    });
    for _ in 0..SIGNALS {
        assert_eq!(hos_sync_event_signal(e), 1, "the last signal was claimed before this one");
        hos_sync_sema_acquire(ack);
    }
    assert_eq!(claimed.load(SeqCst), SIGNALS);
    stop.store(true, SeqCst);
    hos_sync_event_signal(e);
    waiters.join().unwrap();
}

/// WaitAny is the host's (host/nn_os_sync.c): it polls each holder's object under its own lock, and sleeps until a
/// signal that changed something pokes it. Its two ends here: the poll claims an auto-clear event once and leaves a
/// manual one and a semaphore's count, and a signal says when it changed something.
#[test]
fn wait_any_polls_claim_one_ready_object() {
    let base = keys();
    let (auto, manual, sema) = (base, base + 0x100, base + 0x200);
    hos_sync_event_init(auto, 0, 1);
    hos_sync_event_init(manual, 0, 0);
    hos_sync_sema_init(sema, 0, 2);
    let poll = move || {
        [hos_sync_event_peek(auto), hos_sync_event_peek(manual), hos_sync_sema_ready(sema)].iter().position(|r| *r == 1)
    };
    assert_eq!(poll(), None);
    // (the host's poke: a count of the changes, which a sleeping WaitAny wakes on)
    let pokes = Arc::new(AtomicU32::new(0));
    let p = pokes.clone();
    let signaller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(10));
        hos_sync_sema_release(sema, 1);
        p.fetch_add(1, SeqCst);
        if hos_sync_event_signal(manual) == 1 {
            p.fetch_add(1, SeqCst);
        }
        if hos_sync_event_signal(auto) == 1 {
            p.fetch_add(1, SeqCst);
        }
    });
    until(|| pokes.load(SeqCst) == 3);
    signaller.join().unwrap();
    assert_eq!(poll(), Some(0), "the first ready holder");
    assert_eq!(poll(), Some(1), "the auto-clear event was claimed by the poll that found it");
    assert_eq!(poll(), Some(1), "a manual event stays ready");
    hos_sync_event_clear(manual);
    assert_eq!(poll(), Some(2), "a poll takes nothing from a semaphore");
    assert_eq!(hos_sync_sema_acquire_for(sema, 0), 1);
    assert_eq!(poll(), None);
}

// ---- semaphores ------------------------------------------------------------------------------------------------------
#[test]
fn semaphore_counts_between_zero_and_its_maximum() {
    let s = keys();
    hos_sync_sema_init(s, 2, 3);
    hos_sync_sema_acquire(s);
    assert_eq!(hos_sync_sema_acquire_for(s, 0), 1);
    assert_eq!(hos_sync_sema_acquire_for(s, 0), 0, "none left");
    assert_eq!(hos_sync_sema_ready(s), 0);
    let start = Instant::now();
    assert_eq!(hos_sync_sema_acquire_for(s, 30_000_000), 0);
    assert!(start.elapsed() >= Duration::from_millis(29));
    hos_sync_sema_release(s, 5);
    assert_eq!(table::obj(s, Kind::Sema).state.load(SeqCst), 3, "held to its maximum");
    for _ in 0..3 {
        assert_eq!(hos_sync_sema_acquire_for(s, 1_000_000), 1);
    }
    assert_eq!(hos_sync_sema_acquire_for(s, 0), 0);
    // (no maximum)
    let free = s + 0x100;
    hos_sync_sema_init(free, 0, 0);
    hos_sync_sema_release(free, 1000);
    hos_sync_sema_release(free, i32::MAX);
    assert_eq!(table::obj(free, Kind::Sema).state.load(SeqCst), i32::MAX, "no wrap");
}

#[test]
fn semaphore_release_ends_an_acquire_and_a_timed_one() {
    let s = keys();
    hos_sync_sema_init(s, 0, 0);
    let waiters = thread::spawn(move || {
        threads(2, move |me| {
            if me == 1 {
                hos_sync_sema_acquire(s);
            } else {
                assert_eq!(hos_sync_sema_acquire_for(s, 10_000_000_000), 1);
            }
        });
    });
    until(|| table::obj(s, Kind::Sema).waiters.load(SeqCst) == 2);
    hos_sync_sema_release(s, 2);
    waiters.join().unwrap();
    assert_eq!(table::obj(s, Kind::Sema).state.load(SeqCst), 0);
}

/// Three permits among eight threads: never more than three inside, and every acquire comes back.
#[test]
fn semaphore_admits_its_count_among_eight_threads() {
    const ROUNDS: u32 = 5_000;
    let s = keys();
    hos_sync_sema_init(s, 3, 3);
    let inside = Arc::new(AtomicI32::new(0));
    let i = inside.clone();
    threads(8, move |me| {
        for round in 0..ROUNDS {
            match (me + u64::from(round)) % 3 {
                0 => hos_sync_sema_acquire(s),
                1 => while hos_sync_sema_acquire_for(s, 1_000_000) == 0 {},
                _ => {
                    while hos_sync_sema_acquire_for(s, 0) == 0 {
                        thread::yield_now();
                    }
                }
            }
            assert!(i.fetch_add(1, SeqCst) < 3, "more inside than the semaphore's count");
            i.fetch_sub(1, SeqCst);
            hos_sync_sema_release(s, 1);
        }
    });
    let o = table::obj(s, Kind::Sema);
    assert_eq!((o.state.load(SeqCst), o.waiters.load(SeqCst)), (3, 0));
}

// ---- reader/writer locks ---------------------------------------------------------------------------------------------
#[test]
fn rwlock_owner_may_read_and_relock_and_others_wait() {
    let l = keys();
    hos_sync_init(l, Kind::RwLock as u32);
    assert_eq!(hos_sync_rw_write(l, 1, 0), 1);
    assert_eq!(hos_sync_rw_write(l, 1, 1), 1, "its owner relocks");
    assert_eq!(hos_sync_rw_read(l, 1, 0), 1, "its owner reads");
    assert_eq!(hos_sync_rw_write_held(l, 1), 1);
    assert_eq!(hos_sync_rw_write_held(l, 2), 0);
    assert_eq!(hos_sync_rw_read(l, 2, 1), 0);
    assert_eq!(hos_sync_rw_write(l, 2, 1), 0);
    hos_sync_rw_unread(l);
    hos_sync_rw_unwrite(l, 2); // (not the owner: nothing)
    hos_sync_rw_unwrite(l, 1);
    assert_eq!(hos_sync_rw_read(l, 2, 1), 0, "held once more");
    hos_sync_rw_unwrite(l, 1);
    assert_eq!(hos_sync_rw_write_held(l, 1), 0);
    assert_eq!(hos_sync_rw_read(l, 2, 1), 1);
    assert_eq!(hos_sync_rw_read(l, 3, 1), 1, "readers together");
    assert_eq!(hos_sync_rw_write(l, 1, 1), 0, "no writer beside readers");
    hos_sync_rw_unread(l);
    assert_eq!(hos_sync_rw_write(l, 1, 1), 0);
    hos_sync_rw_unread(l);
    hos_sync_rw_unread(l); // (no reader in: nothing)
    assert_eq!(table::obj(l, Kind::RwLock).state.load(SeqCst), 0);
    assert_eq!(hos_sync_rw_write(l, 1, 1), 1);
    hos_sync_rw_unwrite(l, 1);
}

#[test]
fn rwlock_readers_hold_it_together_and_a_writer_waits_for_them() {
    let l = keys();
    let together = Arc::new(Barrier::new(5));
    let wrote = Arc::new(AtomicBool::new(false));
    let (t, w) = (together.clone(), wrote.clone());
    let readers = thread::spawn(move || {
        threads(4, move |me| {
            hos_sync_rw_read(l, me, 0);
            t.wait(); // (all four inside at once, and the test's thread with them)
            t.wait();
            assert!(!w.load(SeqCst), "a writer in beside readers");
            hos_sync_rw_unread(l);
        });
    });
    together.wait();
    let w = wrote.clone();
    let writer = thread::spawn(move || {
        hos_sync_rw_write(l, 9, 0);
        w.store(true, SeqCst);
        hos_sync_rw_unwrite(l, 9);
    });
    until(|| table::obj(l, Kind::RwLock).waiters.load(SeqCst) == 1);
    assert_eq!(hos_sync_rw_read(l, 5, 1), 1, "a reader comes in while a writer waits");
    hos_sync_rw_unread(l);
    together.wait();
    readers.join().unwrap();
    writer.join().unwrap();
    assert!(wrote.load(SeqCst));
}

/// A writer that cannot have the lock never turns a reader away. While one thread holds a read lock, writers try
/// for it without a pause, and one sleeps for it: every TryAcquireReadLock made meanwhile gets in, as it does under
/// host/nn_os_sync.c's lock, where a writer looks at the readers and takes the lock in one step. (A writer that
/// named itself owner before it looked at the readers turned these away.)
#[test]
fn rwlock_writer_that_waits_for_readers_never_turns_a_reader_away() {
    const TRIES: u32 = 200_000;
    let l = keys();
    hos_sync_init(l, Kind::RwLock as u32);
    assert_eq!(hos_sync_rw_read(l, 1, 0), 1);
    let stop = Arc::new(AtomicBool::new(false));
    let trying = Arc::new(Barrier::new(4));
    let writers: Vec<_> = (2..=4)
        .map(|me| {
            let (stop, trying) = (stop.clone(), trying.clone());
            thread::spawn(move || {
                trying.wait();
                let mut got = 0u32;
                while !stop.load(SeqCst) {
                    got += hos_sync_rw_write(l, me, 1) as u32;
                }
                got
            })
        })
        .collect();
    let sleeper = thread::spawn(move || {
        hos_sync_rw_write(l, 5, 0);
        hos_sync_rw_unwrite(l, 5);
    });
    let o = table::obj(l, Kind::RwLock);
    until(|| o.waiters.load(SeqCst) == 1);
    trying.wait();
    for n in 0..TRIES {
        assert_eq!(
            hos_sync_rw_read(l, 9, 1),
            1,
            "try {n}: a reader turned away by a writer that does not hold the lock"
        );
        assert_eq!(o.owner.load(SeqCst), 0, "a writer named itself owner beside readers");
        hos_sync_rw_unread(l); // (this wakes the sleeping writer, which tries again and sleeps again)
    }
    stop.store(true, SeqCst);
    for w in writers {
        assert_eq!(w.join().unwrap(), 0, "a writer got in beside a reader");
    }
    assert_eq!(o.state.load(SeqCst), 1, "the first reader is still the only one in");
    hos_sync_rw_unread(l);
    sleeper.join().unwrap();
    assert_eq!((o.owner.load(SeqCst), o.state.load(SeqCst), o.waiters.load(SeqCst)), (0, 0, 0));
}

/// Deterministic controlled interleaving for F1: pause a writer inside `rw_write_take` while a reader holds
/// the lock, then run `TryAcquireReadLock` on another thread while the writer is paused at that exact point.
#[test]
fn rwlock_paused_writer_attempt_does_not_reject_concurrent_reader() {
    use std::sync::mpsc;

    let l = keys();
    hos_sync_init(l, Kind::RwLock as u32);
    assert_eq!(hos_sync_rw_read(l, 1, 0), 1);
    let o = table::obj(l, Kind::RwLock);
    let (paused_tx, paused_rx) = mpsc::channel();
    let (resume_tx, resume_rx) = mpsc::channel();
    let writer = thread::spawn(move || {
        crate::prim::rw_test_hook::set(Some(Box::new(move || {
            let _ = paused_tx.send(());
            let _ = resume_rx.recv_timeout(Duration::from_secs(5));
        })));
        let got = hos_sync_rw_write(l, 2, 1);
        crate::prim::rw_test_hook::set(None);
        got
    });
    // Bounded wait so a regression where the writer acquires without hitting the hook fails instead of hanging.
    paused_rx.recv_timeout(Duration::from_secs(5)).expect("writer must fail to acquire and pause inside rw_write_take");
    assert_eq!(o.owner.load(SeqCst), 0, "writer must not publish speculative owner while reader holds lock");
    assert_eq!(o.state.load(SeqCst), 1, "state must still reflect only the active reader");
    assert_eq!(
        hos_sync_rw_read(l, 9, 1),
        1,
        "concurrent TryAcquireReadLock must succeed while a writer attempt is paused"
    );
    assert_eq!(o.state.load(SeqCst), 2);
    hos_sync_rw_unread(l);
    // Resume the paused writer (or dropping resume_tx on panic unblocks it cleanly) and verify it failed to acquire.
    let _ = resume_tx.send(());
    assert_eq!(writer.join().unwrap(), 0);
    hos_sync_rw_unread(l);
    assert_eq!((o.owner.load(SeqCst), o.state.load(SeqCst), o.waiters.load(SeqCst)), (0, 0, 0));
}

/// Six readers and two writers: a writer is alone, readers are never beside one, and nobody is left asleep.
#[test]
fn rwlock_excludes_writers_among_eight_threads() {
    const ROUNDS: u32 = 5_000;
    let l = keys();
    let readers = Arc::new(AtomicI32::new(0));
    let writers = Arc::new(AtomicI32::new(0));
    let (r, w) = (readers.clone(), writers.clone());
    threads(8, move |me| {
        for round in 0..ROUNDS {
            let try_only = round % 4 == 3;
            if me <= 2 {
                if hos_sync_rw_write(l, me, i32::from(try_only)) == 0 {
                    continue;
                }
                assert_eq!(w.fetch_add(1, SeqCst), 0, "two writers");
                assert_eq!(r.load(SeqCst), 0, "a reader beside a writer");
                assert_eq!(hos_sync_rw_read(l, me, 0), 1);
                hos_sync_rw_unread(l);
                w.fetch_sub(1, SeqCst);
                hos_sync_rw_unwrite(l, me);
            } else {
                if hos_sync_rw_read(l, me, i32::from(try_only)) == 0 {
                    continue;
                }
                r.fetch_add(1, SeqCst);
                assert_eq!(w.load(SeqCst), 0, "a writer beside a reader");
                r.fetch_sub(1, SeqCst);
                hos_sync_rw_unread(l);
            }
        }
    });
    let o = table::obj(l, Kind::RwLock);
    assert_eq!((o.owner.load(SeqCst), o.state.load(SeqCst), o.waiters.load(SeqCst)), (0, 0, 0));
}

// ---- the table and the cache -----------------------------------------------------------------------------------------
#[test]
fn lookup_misses_once_and_then_hits() {
    alone_in_the_cache();
    let k = keys();
    assert!(!testing::cached(k, Kind::Event));
    let o = table::obj(k, Kind::Event);
    assert!(testing::cached(k, Kind::Event));
    assert!(std::ptr::eq(o, table::obj(k, Kind::Event)));
    assert_eq!(o.key(), k);
    assert!(!testing::cached(k, Kind::Sema), "another kind is not this object");
    assert!(!testing::cached(k + 8, Kind::Event));
    assert!(std::mem::size_of::<table::Obj>() <= 256 && std::mem::align_of::<table::Obj>() == 64);
}

#[test]
fn an_address_of_another_kind_is_made_again() {
    let k = keys();
    hos_sync_event_init(k, 1, 0);
    // (the game's memory reused for a semaphore with no finalize)
    assert_eq!(hos_sync_sema_ready(k), 0, "the event's state is not the semaphore's count");
    assert!(!testing::cached(k, Kind::Event));
    assert_eq!(hos_sync_event_wait(k, 0, 1), 0, "and the event made again is new");
}

#[test]
fn an_address_finalized_and_initialized_again_is_new() {
    let _alone = graves();
    let k = keys();
    assert_eq!(hos_sync_mutex_try_lock(k, 1), 1);
    let first = table::obj(k, Kind::Mutex);
    hos_sync_drop(k);
    assert!(testing::dead(first));
    assert!(!testing::cached(k, Kind::Mutex), "a dead object is no hit");
    hos_sync_init(k, Kind::Mutex as u32);
    let again = table::obj(k, Kind::Mutex);
    assert!(std::ptr::eq(first, again), "its own memory, as it was (a stack object every frame makes no new one)");
    assert_eq!(hos_sync_mutex_try_lock(k, 2), 1, "the old owner is gone");
    unlock(k, 2);
    // (initialized again with no finalize: new all the same)
    hos_sync_event_init(k + 0x100, 1, 0);
    hos_sync_event_init(k + 0x100, 0, 1);
    assert_eq!(hos_sync_event_wait(k + 0x100, 0, 1), 0);
    // (used after its finalize with no initialize: made on first use, new)
    lock(k + 0x200, 1);
    hos_sync_drop(k + 0x200);
    assert_eq!(hos_sync_mutex_try_lock(k + 0x200, 2), 1);
    hos_sync_drop(k + 0x200);
    hos_sync_drop(k + 0x200); // (twice: nothing)
}

#[test]
fn more_objects_than_the_cache_holds_are_all_found() {
    alone_in_the_cache();
    const N: u64 = 20_000; // (the cache holds 8192)
    let base = keys();
    let key = |i: u64| base + i * 0x80; // (an array of objects: a power-of-two stride)
    let ids: Vec<u32> = (0..N)
        .map(|i| {
            hos_sync_sema_init(key(i), (i % 1000) as i32, 0);
            table::obj(key(i), Kind::Sema).id()
        })
        .collect();
    let cached = (0..N).filter(|&i| testing::cached(key(i), Kind::Sema)).count();
    assert!((4096..=8192).contains(&cached), "{cached} of {N} in the cache: the hash spreads a stride over the sets");
    for i in 0..N {
        let o = table::obj(key(i), Kind::Sema);
        assert_eq!((o.id(), o.key(), o.state.load(Relaxed)), (ids[i as usize], key(i), (i % 1000) as i32));
    }
    assert!(testing::cached(key(N - 1), Kind::Sema), "an evicted one is put back by its lookup");
}

#[test]
fn a_finalized_object_goes_to_another_address_only_after_its_wait() {
    let _alone = graves();
    const N: u64 = 2_000;
    let base = keys();
    let old: Vec<u32> = (0..N).map(|i| table::obj(base + i * 0x40, Kind::Event).id()).collect();
    for i in 0..N {
        hos_sync_drop(base + i * 0x40);
    }
    assert_eq!(testing::addresses_in(base..base + 0x80_0000), N as usize, "the tombstones keep their addresses");
    // (one made again before the wait is over is not given away)
    hos_sync_event_init(base, 1, 0);
    testing::reclaim_after(Duration::from_secs(29));
    assert_eq!(testing::addresses_in(base..base + 0x80_0000), N as usize);
    // (the wait over: a dead object's memory is a spare, and a new address takes it. The reclaim and the reuse are
    // one step under the table's lock, so no other test's new object takes the spare between them)
    let stolen = table::slot(old[1]).unwrap();
    let other = base + 0x80_0000;
    assert!(
        testing::reclaim_then_reuse(Duration::from_secs(31), old[1], other, Kind::Sema),
        "the reclaimed object was not given to the spares, or a new address did not take it"
    );
    assert_eq!(testing::addresses_in(base..base + 0x80_0000), 1, "the table does not grow with dead addresses");
    assert_eq!(hos_sync_event_wait(base, 0, 1), 1);
    // (the old address finds a new object, not the one that is the other address's now)
    assert!(std::ptr::eq(table::obj(other, Kind::Sema), stolen));
    hos_sync_sema_init(other, 7, 0);
    assert_eq!(hos_sync_event_wait(base + 0x40, 0, 1), 0);
    assert!(!std::ptr::eq(table::obj(base + 0x40, Kind::Event), stolen));
    assert_eq!((stolen.key(), stolen.state.load(Relaxed)), (other, 7));
}

/// A game loop that initializes and finalizes the same objects every frame (an event on a stack) keeps one grave an
/// object, whatever the number of frames, and no new address: the finalize itself retires what is due, and adds a
/// record only for an object that has none.
#[test]
fn addresses_finalized_and_initialized_again_keep_one_grave_each() {
    let _alone = graves(); // (a test that moves the graves' clock would give these away between two frames)
    const SLOTS: u64 = 8;
    const FRAMES: u32 = 12_000;
    let base = keys();
    let key = |i: u64| base + i * 0x40;
    let ids: Vec<u32> = (0..SLOTS).map(|i| table::obj(key(i), Kind::Event).id()).collect();
    for frame in 0..FRAMES {
        for i in 0..SLOTS {
            hos_sync_event_init(key(i), 1, 1);
            assert_eq!(table::obj(key(i), Kind::Event).id(), ids[i as usize], "frame {frame}: its own memory");
            hos_sync_drop(key(i));
        }
        assert_eq!(testing::graves_of(&ids), SLOTS as usize, "frame {frame}: one grave an object, no more");
    }
    assert_eq!(testing::addresses_in(base..base + 0x100_0000), SLOTS as usize);
    // (the frames over, and no new address made after: finalizes of addresses the table has retire them. The first,
    // 31 s on, finds each record older than its object's last finalize and keeps it 30 s more; the second gives the
    // eight to the spares)
    let more = [table::obj(key(SLOTS), Kind::Event).id(), table::obj(key(SLOTS + 1), Kind::Event).id()];
    testing::kill_after(key(SLOTS), Duration::from_secs(31));
    assert_eq!(testing::graves_of(&ids), SLOTS as usize, "finalized again since: not given away 30 s after the first");
    assert_eq!(testing::addresses_in(base..base + 0x100_0000), SLOTS as usize + 2);
    testing::kill_after(key(SLOTS + 1), Duration::from_secs(31));
    assert_eq!((testing::graves_of(&ids), testing::graves_of(&more)), (0, 1), "the eight and the first of the two");
    assert_eq!(testing::addresses_in(base..base + 0x100_0000), 1, "their addresses forgotten");
}

#[test]
fn a_condition_variable_with_a_waiter_in_is_not_given_away() {
    let _alone = graves();
    let cv = keys();
    let m = cv + 0x100;
    let waiter = thread::spawn(move || {
        lock(m, 2);
        hos_sync_cv_wait(cv, m, 2, 300_000_000);
        unlock(m, 2);
    });
    let o = table::obj(cv, Kind::Cond);
    until(|| o.cv_waiting.load(SeqCst) == 1);
    hos_sync_drop(cv); // (finalized under its waiter: a misuse)
    testing::reclaim_after(Duration::from_secs(31));
    assert_eq!(testing::addresses_in(cv..cv + 1), 1, "its memory stays its address's while the waiter is in");
    waiter.join().unwrap();
    // (looked at again 30 s on, the waiter out: given away)
    testing::reclaim_after(Duration::from_secs(31));
    assert_eq!(testing::addresses_in(cv..cv + 1), 0);
}

#[test]
fn threads_that_meet_at_a_new_address_get_one_object() {
    let base = keys();
    let found = Arc::new(std::sync::Mutex::new(Vec::new()));
    let f = found.clone();
    threads(8, move |_| {
        let ids: Vec<u32> = (0..2_000).map(|i| table::obj(base + i * 0x40, Kind::Mutex).id()).collect();
        f.lock().unwrap().push(ids);
    });
    let found = found.lock().unwrap();
    assert!(found.iter().all(|ids| *ids == found[0]));
    let mut ids = found[0].clone();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 2_000, "one object an address");
}

#[test]
fn an_address_too_large_for_an_identity_goes_through_the_table() {
    let k = (1 << 60) | keys();
    assert_eq!(hos_sync_mutex_try_lock(k, 1), 1);
    assert_eq!(hos_sync_mutex_try_lock(k, 2), 0);
    assert!(!testing::cached(k, Kind::Mutex));
    let word = AtomicU32::new(0);
    fresh(&word);
    unlock_word(k, &word, 2, 1);
    assert_eq!((word.load(Relaxed), marks(&word)), (0, 0), "its word is left alone");
    assert_eq!(hos_sync_mutex_try_lock(k, 2), 1);
    hos_sync_drop(k);
    assert_eq!(hos_sync_mutex_try_lock(k, 3), 1, "made again after its finalize");
}
