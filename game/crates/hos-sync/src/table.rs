//! The objects and their lookup by guest address.
//!
//! An object is never given back to the heap: it lives in a chunk of 1024 that stays for the run, and its number
//! (chunk and place) names it. So a number kept anywhere (the cache, a guest `MutexType`) always names an object's
//! memory, and is checked by the object's identity word: the address and the kind in one atomic, 0 while the object is
//! dead. A finalized object stays its address's (the same address initialized again takes it as it is: an object on a
//! stack, every frame) and goes to another address only 30 s later, and not while a condition variable's waiter is
//! still in it.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release, SeqCst};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicU64};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};

/// The kinds, numbered as host/nn_os_sync.c's `K_*` (its queue, 5, and the rest are its own).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Kind {
    Mutex = 1,
    Cond = 2,
    Event = 3,
    Sema = 4,
    RwLock = 6,
}

impl Kind {
    pub(crate) fn of(n: u32) -> Option<Kind> {
        [Kind::Mutex, Kind::Cond, Kind::Event, Kind::Sema, Kind::RwLock].into_iter().find(|k| *k as u32 == n)
    }
}

/// A condition variable's handoff (host/nn_os_sync.c, `cv_enter` to `cv_reserve`), under the object's lock: its
/// generation, its waiters, the mutex they wait with, and the mutexes its signals reserved, each with the generation
/// its signal was made at.
#[derive(Default)]
pub(crate) struct Slow {
    pub(crate) generation: u64,
    pub(crate) waiters_in: u32,
    pub(crate) mixed: bool,
    /// The mutex's number, 0 for none.
    pub(crate) mutex: u32,
    pub(crate) owed: usize,
    pub(crate) owed_mutex: [u32; 8],
    pub(crate) owed_generation: [u64; 8],
}

/// One guest object. What a call that does not block reads comes first, in one cache line.
#[repr(C, align(64))]
pub(crate) struct Obj {
    /// The address and the kind ([`ident`]), 0 while dead: written last when the object is made, first when it dies.
    ident: AtomicU64,
    /// Mutex, reader/writer lock: the thread that holds it (for writing), 0 for none.
    pub(crate) owner: AtomicU64,
    /// Event: signaled. Semaphore: its count. Reader/writer lock: its readers.
    pub(crate) state: AtomicI32,
    /// Mutex, reader/writer lock: how many times the owner holds it (the owner's alone).
    pub(crate) count: AtomicU32,
    /// Threads asleep on it, or about to be: a release wakes only then.
    pub(crate) waiters: AtomicU32,
    /// Mutex: condition variable waiters a signal woke that it is owed to.
    pub(crate) reserved: AtomicI32,
    /// Condition variable: waiters counted in before they take its lock, which a signal reads without it.
    pub(crate) cv_waiting: AtomicU32,
    /// Semaphore: its maximum, 0 for none.
    pub(crate) limit: AtomicI32,
    /// Event: a wait that finds it signaled clears it.
    pub(crate) auto_clear: AtomicBool,
    kind: AtomicU8,
    /// How many times this memory was made an object: a condition variable's waiter still in from an earlier one
    /// (a misuse) is told apart by it.
    pub(crate) life: AtomicU32,
    pub(crate) spin_misses: AtomicU32,
    pub(crate) spin_waits: AtomicU32,
    id: u32,
    key: AtomicU64,
    pub(crate) lk: Mutex<Slow>,
    pub(crate) cv: Condvar,
}

impl Obj {
    fn new(id: u32) -> Obj {
        Obj {
            ident: AtomicU64::new(0),
            owner: AtomicU64::new(0),
            state: AtomicI32::new(0),
            count: AtomicU32::new(0),
            waiters: AtomicU32::new(0),
            reserved: AtomicI32::new(0),
            cv_waiting: AtomicU32::new(0),
            limit: AtomicI32::new(0),
            auto_clear: AtomicBool::new(false),
            kind: AtomicU8::new(0),
            life: AtomicU32::new(0),
            spin_misses: AtomicU32::new(0),
            spin_waits: AtomicU32::new(0),
            id,
            key: AtomicU64::new(0),
            lk: Mutex::new(Slow::default()),
            cv: Condvar::new(),
        }
    }

    /// Its number: never 0.
    pub(crate) fn id(&self) -> u32 {
        self.id
    }

    /// The guest address it is, or was last.
    pub(crate) fn key(&self) -> u64 {
        self.key.load(Relaxed)
    }

    /// (the table's lock held) This memory as `key`'s new object of `kind`: dead while its state is cleared, the
    /// identity last. Its lock and condition variable stay as they are, and a waiter still asleep on them is of the
    /// life before.
    fn remake(&self, key: u64, kind: Kind) {
        self.ident.store(0, Release);
        self.kind.store(0, Relaxed);
        self.life.fetch_add(1, SeqCst);
        *lock(&self.lk) = Slow::default();
        self.owner.store(0, Relaxed);
        self.state.store(0, Relaxed);
        self.count.store(0, Relaxed);
        self.waiters.store(0, Relaxed);
        self.reserved.store(0, Relaxed);
        self.cv_waiting.store(0, Relaxed);
        self.limit.store(0, Relaxed);
        self.auto_clear.store(false, Relaxed);
        self.spin_misses.store(0, Relaxed);
        self.spin_waits.store(0, Relaxed);
        self.key.store(key, Relaxed);
        self.kind.store(kind as u8, Relaxed);
        self.ident.store(ident(key, kind), Release);
    }
}

/// A lock taken whatever a panic left of it (the game aborts on one; the tests go on).
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An address and a kind as one word: the kind over an address under 2^60 (the Switch's are under 2^39). 0, which no
/// live object has, for a larger one: such an object is found through the table alone.
fn ident(key: u64, kind: Kind) -> u64 {
    if key >> 60 == 0 { key | (kind as u64) << 60 } else { 0 }
}

// ---- the objects' memory -------------------------------------------------------------------------------------------
const CHUNK_BITS: u32 = 10;
const CHUNK: usize = 1 << CHUNK_BITS;
/// (4M objects, as host/nn_os_sync.c numbers at most)
const CHUNKS: usize = 4096;
static SLAB: [OnceLock<Box<[Obj]>>; CHUNKS] = [const { OnceLock::new() }; CHUNKS];

/// The object a number names; `None` for 0 and for a number no object has yet.
pub(crate) fn slot(id: u32) -> Option<&'static Obj> {
    if id == 0 {
        return None;
    }
    SLAB.get((id >> CHUNK_BITS) as usize)?.get().map(|chunk| &chunk[id as usize & (CHUNK - 1)])
}

// ---- the table: every address that has an object, live or dead -------------------------------------------------------
/// A dead object's wait before another address may take its memory.
const GRAVE_AGE: Duration = Duration::from_secs(30);

struct Grave {
    id: u32,
    life: u32,
    at: Instant,
}

struct Table {
    by_key: BTreeMap<u64, u32>,
    /// Numbers given so far.
    made: u32,
    /// Objects no address has.
    free: Vec<u32>,
    /// The finalized ones, oldest first.
    graves: VecDeque<Grave>,
}

static TABLE: RwLock<Table> =
    RwLock::new(Table { by_key: BTreeMap::new(), made: 0, free: Vec::new(), graves: VecDeque::new() });

impl Table {
    fn at(&self, key: u64) -> Option<&'static Obj> {
        slot(*self.by_key.get(&key)?)
    }

    fn live(&self, key: u64, kind: Kind) -> Option<&'static Obj> {
        self.at(key).filter(|o| o.kind.load(Relaxed) == kind as u8)
    }

    /// `key`'s object made (again) as `kind`: in the memory the address has, its own tombstone or an object of
    /// another kind the game dropped without a word, else in a spare's or new memory.
    fn make(&mut self, key: u64, kind: Kind) -> &'static Obj {
        let o = match self.at(key) {
            Some(o) => o,
            None => {
                self.reclaim(Instant::now());
                let o = self.spare();
                self.by_key.insert(key, o.id);
                o
            }
        };
        o.remake(key, kind);
        o
    }

    fn spare(&mut self) -> &'static Obj {
        if let Some(o) = self.free.pop().and_then(slot) {
            return o;
        }
        let id = self.made + 1;
        let chunk = (id >> CHUNK_BITS) as usize;
        assert!(chunk < CHUNKS, "os: no room for another sync object ({} made)", self.made);
        SLAB[chunk].get_or_init(|| (0..CHUNK).map(|i| Obj::new((chunk << CHUNK_BITS | i) as u32)).collect());
        self.made = id;
        slot(id).expect("the chunk was just made")
    }

    /// The objects finalized over 30 s before `now` and not made again since given to the spares, their addresses
    /// forgotten; one a condition variable's waiter is still in (a misuse) is looked at again 30 s on.
    fn reclaim(&mut self, now: Instant) {
        while self.graves.front().is_some_and(|g| now.saturating_duration_since(g.at) > GRAVE_AGE) {
            let Some(g) = self.graves.pop_front() else { break };
            let Some(o) = slot(g.id) else { continue };
            if o.kind.load(Relaxed) != 0 || o.life.load(Relaxed) != g.life {
                continue;
            }
            if o.cv_waiting.load(SeqCst) > 0 {
                self.graves.push_back(Grave { at: now, ..g });
                continue;
            }
            let key = o.key();
            if self.by_key.get(&key) == Some(&g.id) {
                self.by_key.remove(&key);
            }
            self.free.push(g.id);
        }
    }
}

fn table() -> std::sync::RwLockWriteGuard<'static, Table> {
    TABLE.write().unwrap_or_else(PoisonError::into_inner)
}

/// `key`'s object of `kind`, made on first use (nn::os has static initializers).
pub(crate) fn obj(key: u64, kind: Kind) -> &'static Obj {
    let want = ident(key, kind);
    if want != 0
        && let Some(o) = cache_find(key, want)
    {
        return o;
    }
    let o = lookup(key, kind);
    if want != 0 {
        cache_put(key, o.id);
    }
    o
}

fn lookup(key: u64, kind: Kind) -> &'static Obj {
    if let Some(o) = TABLE.read().unwrap_or_else(PoisonError::into_inner).live(key, kind) {
        return o;
    }
    let mut t = table();
    match t.live(key, kind) {
        Some(o) => o,
        None => t.make(key, kind),
    }
}

/// `key` initialized: its object as new, whatever was there.
pub(crate) fn fresh(key: u64, kind: Kind) -> &'static Obj {
    let o = table().make(key, kind);
    if ident(key, kind) != 0 {
        cache_put(key, o.id);
    }
    o
}

/// `key` finalized: its object dead, of whatever kind.
pub(crate) fn kill(key: u64) {
    let mut t = table();
    let Some(o) = t.at(key).filter(|o| o.kind.load(Relaxed) != 0) else { return };
    o.ident.store(0, Release);
    o.kind.store(0, Relaxed);
    if !crate::config(crate::KEEP_DEAD) {
        t.graves.push_back(Grave { id: o.id, life: o.life.load(Relaxed), at: Instant::now() });
    }
}

/// A mutex by the number kept in its guest `MutexType` (`word`, when the host could reach it): the object the word
/// names while it is still that address's mutex, else the lookup, after which the word is the object's number.
/// `true` when the word was written.
pub(crate) fn mutex(key: u64, word: Option<&AtomicU32>) -> (&'static Obj, bool) {
    let want = ident(key, Kind::Mutex);
    let Some(word) = word.filter(|_| want != 0) else { return (obj(key, Kind::Mutex), false) };
    if let Some(o) = slot(word.load(Relaxed))
        && o.ident.load(Acquire) == want
    {
        return (o, false);
    }
    let o = obj(key, Kind::Mutex);
    let wrote = word.load(Relaxed) != o.id;
    if wrote {
        word.store(o.id, Relaxed);
    }
    (o, wrote)
}

// ---- the cache: one for every thread, read without a lock ------------------------------------------------------------
const SETS: usize = 1024;
const WAYS: usize = 8;

/// One cache line: eight entries, each a tag (the hash's low half, never 0) over an object's number; 0 is empty.
#[repr(align(64))]
struct Set([AtomicU64; WAYS]);

static CACHE: [Set; SETS] = [const { Set([const { AtomicU64::new(0) }; WAYS]) }; SETS];
static VICTIM: AtomicU32 = AtomicU32::new(0);

/// An address's set and tag (murmur3's finalizer: every address bit reaches both; a multiply and a shift sends an
/// array of objects, a power-of-two stride, to few sets).
fn place(key: u64) -> (&'static Set, u32) {
    let mut h = key >> 3;
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^= h >> 33;
    (&CACHE[(h >> 54) as usize], h as u32 | 1)
}

fn cache_find(key: u64, want: u64) -> Option<&'static Obj> {
    let (set, tag) = place(key);
    set.0.iter().find_map(|e| {
        let e = e.load(Relaxed);
        if (e >> 32) as u32 != tag {
            return None;
        }
        slot(e as u32).filter(|o| o.ident.load(Acquire) == want)
    })
}

/// (a miss) The entry of `key`'s tag replaced, else an empty one filled, else one of the eight in turn.
fn cache_put(key: u64, id: u32) {
    let (set, tag) = place(key);
    let way = set.0.iter().position(|e| {
        let e = e.load(Relaxed);
        e == 0 || (e >> 32) as u32 == tag
    });
    let way = way.unwrap_or_else(|| VICTIM.fetch_add(1, Relaxed) as usize % WAYS);
    set.0[way].store(u64::from(tag) << 32 | u64::from(id), Relaxed);
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// Whether `key`'s object of `kind` is found without the table.
    pub(crate) fn cached(key: u64, kind: Kind) -> bool {
        cache_find(key, ident(key, kind)).is_some()
    }

    /// The graves as they are `after` from now.
    pub(crate) fn reclaim_after(after: Duration) {
        table().reclaim(Instant::now() + after);
    }

    /// How many addresses the table holds, live or dead.
    pub(crate) fn addresses_in(range: std::ops::Range<u64>) -> usize {
        table().by_key.range(range).count()
    }

    pub(crate) fn dead(o: &Obj) -> bool {
        o.ident.load(Relaxed) == 0
    }
}
