//! The counts and the log: per piece, the calls, those answered natively, those left to the lifted code and why, and
//! in check mode the calls compared, not compared and the mismatches.
//!
//! A call's counts are gathered as it runs and published together when it ends, into a table its thread alone writes,
//! under that table's sequence number (odd while it is written): a reader that sees the same even number before and
//! after its copy has a coherent table, every call in it whole (calls = native + lifted; native = compared + not
//! compared + waiting). A thread's table is registered at its first call; when the thread ends its counts are added to
//! the shared retired totals and the table is freed, so short-lived workers leave nothing behind. A snapshot (under the
//! registry's lock, which retirements take too) is the retired totals plus every live table, each coherent; the lines
//! are written from one snapshot. The totals go to the log at most every 10 s (asked every 256 calls of a thread), as a
//! `crowd (HOS_NATIVE_CROWD=...) <piece>: calls ...; ...` line, and again at the close, with a
//! `crowd declines <piece>: ...` line a piece that puts every call left to the lifted code down to its reason
//! (`native_hook::stats` and `native_hook::declines`: the log's clock, the first-mismatch flag, the lines' packing and
//! form; cloth keeps its own flush-every-256 tables, unchanged).

use core::cell::{Cell, RefCell};
use core::sync::atomic::{AtomicI64, AtomicU64, Ordering, fence};
use std::sync::Mutex;

use native_hook::declines::{Class, Key, Table, Why};
use native_hook::stats::{FLUSH_CALLS, Lines, Totals};

use crate::ffi;

/// A piece, as the counts and the log name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Piece {
    Capsule,
    Agent,
    Choose,
}

pub(crate) const PIECES: usize = 3;

impl Piece {
    pub const ALL: [Piece; PIECES] = [Piece::Capsule, Piece::Agent, Piece::Choose];

    /// As the log names it: the piece and its game routine.
    pub fn name(self) -> &'static str {
        ["capsule f_820e2520", "agent f_820e1d60", "choose f_820e3140"][self as usize]
    }
}

/// What is counted of a piece: the calls and their outcomes, then a count a reason (see [`Reason`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum S {
    /// Calls.
    Calls,
    /// Calls answered natively.
    Native,
    /// Calls left to the lifted code (each put down to a reason).
    Lifted,
    /// Check mode: calls compared.
    Checked,
    /// Check mode: calls answered but not compared (the lifted routine could not be run from the hook, the loop's
    /// way out has no site, or a loop's answer was left at its way out unreached).
    Unchecked,
    /// Check mode: calls whose results differed.
    Mismatch,
    /// Check mode: loop answers waiting for their way out (counted as not compared at the close).
    Pending,
}

/// Why a call was left to the lifted code: the hook's own reasons, then the kernel's by code ([`ffi::WHY`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reason {
    /// The float-mode gate: FPCR other than its default but FZ.
    Gate,
    /// `HOS_AB`'s side 1, which runs the switch off.
    Ab,
    /// A range the call writes outside the guest window (the kernel resolved it: never seen).
    Output,
    /// The choice loop: the zero register its set-up clears is not zero.
    Zero,
    /// The choice loop: a frame word it reads is not in the window.
    Frame,
    /// A patch of the build may write the piece's code, or the host cannot tell ([`crate::STOCK`]).
    Patched,
    /// The kernel's reason, by its code.
    Kernel(i32),
}

const NAMED: usize = 7;
/// The hook's reasons, then one a kernel code, then the codes outside [`ffi::WHY`].
const REASONS: usize = 6 + ffi::WHY.len() + 1;
const COUNTS: usize = NAMED + REASONS;
// (a pending count names its piece and slot in a byte each)
const _: () = assert!(COUNTS <= 256 && PIECES <= 256);

impl Reason {
    fn slot(self) -> usize {
        NAMED
            + match self {
                Reason::Gate => 0,
                Reason::Ab => 1,
                Reason::Output => 2,
                Reason::Zero => 3,
                Reason::Frame => 4,
                Reason::Patched => 5,
                Reason::Kernel(k) => {
                    6 + usize::try_from(k).ok().filter(|&k| k < ffi::WHY.len()).unwrap_or(ffi::WHY.len())
                }
            }
    }

    fn why(slot: usize) -> Why {
        let (what, cls) = match slot - NAMED {
            0 => ("gate: FPCR", Class::Call),
            1 => ("HOS_AB: the switch's side off", Class::Call),
            2 => ("memory: an output outside the window", Class::Call),
            3 => ("value: the loop's zero register not zero", Class::Call),
            4 => ("memory: the loop's frame words", Class::Call),
            5 => ("patched or unknown code", Class::Call),
            k if k - 6 < ffi::WHY.len() => (ffi::WHY[k - 6], Class::Kernel),
            _ => (ffi::NO_REASON, Class::Kernel),
        };
        Why { what, cls }
    }
}

/// The log's clock, the first-mismatch flag and the mismatches (added at once, from any thread).
/// The log's clock and the first-mismatch flag.
static TOTALS: Totals<PIECES, COUNTS> = Totals::new();

/// Every count of every piece.
type Counts = [[i64; COUNTS]; PIECES];

/// A thread's published counts: written by that thread alone, under `seq`, read by any.
struct Cells {
    seq: AtomicU64,
    c: [[AtomicI64; COUNTS]; PIECES],
}

impl Cells {
    /// A coherent copy (the writer's sequence number even and unchanged across it).
    fn read(&self, into: &mut Counts) {
        loop {
            let s1 = self.seq.load(Ordering::Acquire);
            if s1 & 1 == 0 {
                let mut t = [[0i64; COUNTS]; PIECES];
                for (row, cells) in t.iter_mut().zip(&self.c) {
                    for (v, c) in row.iter_mut().zip(cells) {
                        *v = c.load(Ordering::Relaxed);
                    }
                }
                fence(Ordering::Acquire);
                if self.seq.load(Ordering::Relaxed) == s1 {
                    for (row, t) in into.iter_mut().zip(&t) {
                        for (v, t) in row.iter_mut().zip(t) {
                            *v += t;
                        }
                    }
                    return;
                }
            }
            core::hint::spin_loop();
        }
    }
}

/// A live table's address in the registry.
struct Live(*const Cells);
// SAFETY: the table is read through atomics only, and freed only by its owner after it left the registry (under the
// registry's lock).
unsafe impl Send for Live {}

/// The live threads' tables, and the counts of the threads that ended.
struct Registry {
    live: Vec<Live>,
    retired: Counts,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry { live: Vec::new(), retired: [[0; COUNTS]; PIECES] });

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A thread's table, registered while the thread lives; at its end its counts go to the retired totals and it is
/// freed.
struct Mine(Box<Cells>, #[cfg(test)] u64);

/// (the tests': a table made before the last reset brings nothing into the retired totals when its thread ends late)
#[cfg(test)]
static EPOCH: AtomicU64 = AtomicU64::new(0);

impl Mine {
    fn new() -> Self {
        let t =
            Box::new(Cells { seq: AtomicU64::new(0), c: [const { [const { AtomicI64::new(0) }; COUNTS] }; PIECES] });
        registry().live.push(Live(&raw const *t));
        Self(
            t,
            #[cfg(test)]
            EPOCH.load(Ordering::Relaxed),
        )
    }
}

impl Drop for Mine {
    fn drop(&mut self) {
        let mut r = registry();
        let me: *const Cells = &raw const *self.0;
        r.live.retain(|l| l.0 != me);
        #[cfg(test)]
        if self.1 != EPOCH.load(Ordering::Relaxed) {
            return;
        }
        for (row, cells) in r.retired.iter_mut().zip(&self.0.c) {
            for (v, c) in row.iter_mut().zip(cells) {
                *v += c.load(Ordering::Relaxed);
            }
        }
    }
}

thread_local! {
    static MINE: Mine = Mine::new();
    /// The running call's counts, published at its end ([`call_done`], [`commit`]): the few cells it touches, not the
    /// whole table, so a call's bookkeeping costs a few stores and its publication only those cells.
    static PENDING_COUNTS: RefCell<Pending> = const { RefCell::new(Pending::EMPTY) };
    static CALLS: Cell<u32> = const { Cell::new(0) };
}

/// The cells a call has counted (piece, slot, amount), in the order first counted. A call counts a handful (at most
/// six: the call, its outcome, its reason, check mode's compare and mismatch); [`PENDING`] leaves room.
struct Pending {
    at: [(u8, u8, i64); PENDING],
    n: usize,
}

const PENDING: usize = 12;

impl Pending {
    const EMPTY: Self = Self { at: [(0, 0, 0); PENDING], n: 0 };
}

fn add(k: Piece, slot: usize, v: i64) {
    let full = PENDING_COUNTS.with_borrow_mut(|p| {
        let (k, slot) = (k as u8, slot as u8);
        if let Some(e) = p.at[..p.n].iter_mut().find(|e| e.0 == k && e.1 == slot) {
            e.2 += v;
            return false;
        }
        if p.n == PENDING {
            return true;
        }
        p.at[p.n] = (k, slot, v);
        p.n += 1;
        false
    });
    if full {
        // (never on the hooks' paths, which count fewer cells: the counts stay exact, this call published in two parts)
        commit();
        add(k, slot, v);
    }
}

/// `v` more (or fewer) of `s` for piece `k`, in the running call's counts.
pub(crate) fn count(k: Piece, s: S, v: i64) {
    add(k, s as usize, v);
}

/// A call of piece `k` left to the lifted code, for reason `r`.
pub(crate) fn lifted(k: Piece, r: Reason) {
    add(k, S::Lifted as usize, 1);
    add(k, r.slot(), 1);
}

/// The running call's counts published to this thread's table, all at once.
pub(crate) fn commit() {
    let pending = PENDING_COUNTS.with_borrow_mut(|p| core::mem::replace(p, Pending::EMPTY));
    if pending.n == 0 {
        return;
    }
    // (a call during the thread's teardown, after its table went: its counts are lost, nothing else)
    let _ = MINE.try_with(|m| {
        let t = &m.0;
        let s = t.seq.load(Ordering::Relaxed);
        t.seq.store(s + 1, Ordering::Relaxed);
        fence(Ordering::Release);
        for &(k, slot, v) in &pending.at[..pending.n] {
            // (this thread alone writes the cell: a plain load and store, no locked add)
            let c = &t.c[usize::from(k)][usize::from(slot)];
            c.store(c.load(Ordering::Relaxed) + v, Ordering::Relaxed);
        }
        t.seq.store(s + 2, Ordering::Release);
    });
}

/// A whole call of piece `k` on the plain path, nothing else of it counted: the call and its outcome (answered, or left
/// to the lifted code and why) published at once, straight into this thread's table, then as [`call_done`]. The hooks'
/// common path: one sequence section of two or three cells, no pending list.
pub(crate) fn plain(k: Piece, outcome: Result<(), Reason>) {
    match outcome {
        Ok(()) => publish(k, &[S::Calls as usize, S::Native as usize]),
        Err(r) => publish(k, &[S::Calls as usize, S::Lifted as usize, r.slot()]),
    }
    tick();
}

/// One more of each of `slots` of piece `k`, published to this thread's table in one sequence section.
fn publish(k: Piece, slots: &[usize]) {
    // (a call during the thread's teardown, after its table went: its counts are lost, nothing else)
    let _ = MINE.try_with(|m| {
        let t = &m.0;
        let s = t.seq.load(Ordering::Relaxed);
        t.seq.store(s + 1, Ordering::Relaxed);
        fence(Ordering::Release);
        for &slot in slots {
            let c = &t.c[k as usize][slot];
            c.store(c.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
        }
        t.seq.store(s + 2, Ordering::Release);
    });
}

/// A call ended: its counts published, and every 256 calls of the thread, the log's line when 10 s have passed.
pub(crate) fn call_done() {
    commit();
    tick();
}

/// A call of this thread ended: every 256, the log's line when 10 s have passed.
fn tick() {
    let n = CALLS.get() + 1;
    CALLS.set(if n >= FLUSH_CALLS { 0 } else { n });
    if n >= FLUSH_CALLS && TOTALS.log_due() {
        log_line(&snapshot());
    }
}

/// Every count as it stands: the retired totals and each live table, each table coherent.
fn snapshot() -> Counts {
    let r = registry();
    let mut t = r.retired;
    for l in &r.live {
        // SAFETY: a live table, not freed while it is in the registry (its owner removes it under this lock first).
        unsafe { &*l.0 }.read(&mut t);
    }
    t
}

/// The totals of piece `k`.
#[cfg(test)]
pub(crate) fn total(k: Piece, s: S) -> i64 {
    snapshot()[k as usize][s as usize]
}

/// The totals of piece `k` put down to reason `r`.
#[cfg(test)]
pub(crate) fn total_why(k: Piece, r: Reason) -> i64 {
    snapshot()[k as usize][r.slot()]
}

/// The capsule's calls, native and lifted counts from one snapshot (a test's).
#[cfg(test)]
pub(crate) fn snapshot_for_test() -> (i64, i64, i64) {
    let t = snapshot()[Piece::Capsule as usize];
    (t[S::Calls as usize], t[S::Native as usize], t[S::Lifted as usize])
}

/// The live tables (a test's: short-lived threads leave none).
#[cfg(test)]
pub(crate) fn live_tables() -> usize {
    registry().live.len()
}

/// The log's line (or lines: each holds whole pieces and stays under the logger's 1023 characters), from `t`.
fn log_line(t: &Counts) {
    let check = crate::mode() == crate::Mode::Check;
    let mut lines = Lines::new(format!("crowd (HOS_NATIVE_CROWD={})", if check { "check" } else { "1" }));
    let mut mism = 0;
    for k in Piece::ALL {
        let s = |x: S| t[k as usize][x as usize];
        mism += s(S::Mismatch);
        let mut part =
            format!(" {}: calls {}, native {}, lifted {}", k.name(), s(S::Calls), s(S::Native), s(S::Lifted));
        if check {
            part += &format!(
                ", compared {}, not compared {}, MISMATCHES {}",
                s(S::Checked),
                s(S::Unchecked) + s(S::Pending),
                s(S::Mismatch)
            );
        }
        lines.push(&part);
    }
    lines.end(&if check { format!("; MISMATCHES in all {mism}") } else { String::new() });
}

/// Piece `k`'s calls and its reasons, from `t` (a call is one record).
fn table(t: &Counts, k: Piece) -> Table {
    let row = &t[k as usize];
    let (calls, lifted) = (row[S::Calls as usize], row[S::Lifted as usize]);
    let keys = (NAMED..COUNTS)
        .filter(|&slot| row[slot] > 0)
        .map(|slot| Key { why: Reason::why(slot), calls: row[slot], records: row[slot], captured: 0 })
        .collect();
    Table { calls, declined: lifted, records: calls, lifted, keys }
}

/// At the close: the count line and a declines line a piece, all from one snapshot (a loop answer still waiting for
/// its way out is said as not compared).
pub(crate) fn end() {
    commit();
    let t = snapshot();
    log_line(&t);
    for k in Piece::ALL {
        table(&t, k).log(&format!("crowd declines {}", k.name()));
    }
}

/// Check mode: a call of piece `k` whose results differed: counted with the call, and the first of the run said in the
/// log (`what`: where).
pub(crate) fn mismatch(k: Piece, what: &str) {
    add(k, S::Mismatch as usize, 1);
    if TOTALS.first_report() {
        host_sys::log::info(&format!("crowd: MISMATCH (the first) in {}: {what}", k.name()));
    }
}

/// (a test's: the counts are read as they stand; kept so the tests read as cloth's)
#[cfg(test)]
pub(crate) fn flush_now() {}

/// Every count, the clock and the first-mismatch report back at zero (a test's: no other thread counting).
#[cfg(test)]
pub(crate) fn reset() {
    let mut r = registry();
    EPOCH.fetch_add(1, Ordering::Relaxed);
    r.retired = [[0; COUNTS]; PIECES];
    for l in &r.live {
        // SAFETY: as in snapshot; no thread counts meanwhile (the tests hold their lock).
        for row in &unsafe { &*l.0 }.c {
            for c in row {
                c.store(0, Ordering::Relaxed);
            }
        }
    }
    drop(r);
    PENDING_COUNTS.with_borrow_mut(|p| *p = Pending::EMPTY);
    CALLS.set(0);
    TOTALS.reset();
}
