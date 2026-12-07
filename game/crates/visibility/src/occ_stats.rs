//! The occlusion stretches' counts, per thread and in total, and their lines: a line every 10 s in check mode, and at
//! the close one line for both pieces and each piece's declines by reason (`native_hook`'s forms).

use core::cell::Cell;
use core::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use native_hook::Mode;
use native_hook::declines::{Class, Key, Table, Why};
use native_hook::stats::{FLUSH_CALLS, Lines, Totals};

/// The two pieces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Piece {
    /// The box loop.
    Boxes,
    /// The frame records.
    Records,
}

const PIECES: usize = 2;
const NAMES: [&str; PIECES] = ["occlusion boxes", "frame records"];

/// Why a call ran lifted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Reason {
    Patched,
    Ab,
    Fpcr,
    Frame,
    SetUp,
    Count,
    Store,
    KernelRange,
    KernelStore,
    KernelAlias,
    KernelValue,
    KernelMode,
    KernelCursor,
    Unknown,
}

impl Reason {
    /// The kernel's reason for a decline (`vis_occloops.h`'s numbers).
    pub(crate) fn kernel(why: core::ffi::c_int) -> Self {
        match why {
            1 => Reason::KernelRange,
            2 => Reason::KernelStore,
            3 => Reason::KernelAlias,
            4 => Reason::KernelValue,
            5 => Reason::KernelMode,
            6 => Reason::KernelCursor,
            _ => Reason::Unknown,
        }
    }
}

const REASONS: [(Reason, &str, Class); 14] = [
    (Reason::Patched, "code patched", Class::Call),
    (Reason::Ab, "HOS_AB side off", Class::Call),
    (Reason::Fpcr, "guest FPCR", Class::Call),
    (Reason::Frame, "frame range", Class::Call),
    (Reason::SetUp, "set-up values", Class::Call),
    (Reason::Count, "box count", Class::Call),
    (Reason::Store, "store range", Class::Call),
    (Reason::KernelRange, "range", Class::Kernel),
    (Reason::KernelStore, "store", Class::Kernel),
    (Reason::KernelAlias, "records over what the loop reads", Class::Kernel),
    (Reason::KernelValue, "FZ boundary value", Class::Kernel),
    (Reason::KernelMode, "corner mode", Class::Kernel),
    (Reason::KernelCursor, "null cursor", Class::Kernel),
    (Reason::Unknown, "unknown decline reason", Class::Unexplained),
];

/// What a call came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Outcome {
    /// Answered on the host.
    Native,
    /// Declined: lifted.
    Declined(Reason),
    /// Check mode: the answer is waiting for the way out (counted as not compared until it is compared).
    Pending,
    /// Check mode: compared at the way out (the pending call taken off "not compared").
    Compared { mismatch: bool },
    /// Check mode: not compared (its copy could not be made).
    Unchecked,
}

const NATIVE: usize = 0;
const COMPARED: usize = 1;
const MISMATCH: usize = 2;
const UNCHECKED: usize = 3;
const FIRST_REASON: usize = 4;
const COUNTS: usize = FIRST_REASON + REASONS.len();
static TOTALS: Totals<PIECES, COUNTS> = Totals::new();
type Slots = [[AtomicI64; COUNTS]; PIECES];
static LIVE: Mutex<Vec<Arc<Slots>>> = Mutex::new(Vec::new());

struct ThreadCounts {
    slots: Arc<Slots>,
    until_report: Cell<u32>,
}

fn live() -> MutexGuard<'static, Vec<Arc<Slots>>> {
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ThreadCounts {
    fn new() -> Self {
        let slots = Arc::new([const { [const { AtomicI64::new(0) }; COUNTS] }; PIECES]);
        live().push(Arc::clone(&slots));
        Self { slots, until_report: Cell::new(FLUSH_CALLS) }
    }
}

impl Drop for ThreadCounts {
    fn drop(&mut self) {
        // (a pending answer this thread leaves stays counted as not compared)
        let mut live = live();
        for (p, row) in self.slots.iter().enumerate() {
            for (i, slot) in row.iter().enumerate() {
                TOTALS.add(p, i, slot.load(Relaxed));
            }
        }
        live.retain(|slots| !Arc::ptr_eq(slots, &self.slots));
    }
}

thread_local! {
    static LOCAL: ThreadCounts = ThreadCounts::new();
}

/// Whether this is the run's first mismatch (its detail is logged once).
pub(crate) fn first_report() -> bool {
    TOTALS.first_report()
}

/// A call's outcome counted on this thread; in check mode the line every 10 s.
#[inline]
pub(crate) fn count(mode: Mode, piece: Piece, outcome: Outcome) {
    let row = piece as usize;
    let due = LOCAL.with(|thread| {
        // Only this thread writes its slots; the closing thread may read them while the worker lives.
        let bump = |slot: usize, by: i64| {
            let s = &thread.slots[row][slot];
            s.store(s.load(Relaxed) + by, Relaxed);
        };
        match outcome {
            Outcome::Native => bump(NATIVE, 1),
            Outcome::Declined(reason) => bump(FIRST_REASON + reason as usize, 1),
            Outcome::Pending | Outcome::Unchecked => bump(UNCHECKED, 1),
            Outcome::Compared { mismatch } => {
                bump(UNCHECKED, -1);
                bump(if mismatch { MISMATCH } else { COMPARED }, 1);
            }
        }
        // (the line's clock: check mode's calls, counted at their entry)
        if mode != Mode::Check || matches!(outcome, Outcome::Compared { .. }) {
            return false;
        }
        let remaining = thread.until_report.get() - 1;
        thread.until_report.set(if remaining == 0 { FLUSH_CALLS } else { remaining });
        remaining == 0
    });
    if due && TOTALS.log_due() {
        let _ = log_counts(mode);
    }
}

fn snapshot() -> [[i64; COUNTS]; PIECES] {
    // A retiring worker moves its counts into TOTALS under this same lock, so each thread is counted once.
    let live = live();
    let mut sum = core::array::from_fn(|p| core::array::from_fn(|i| TOTALS.get(p, i)));
    for slots in live.iter() {
        for (total, row) in sum.iter_mut().zip(slots.iter()) {
            for (t, s) in total.iter_mut().zip(row.iter()) {
                *t += s.load(Relaxed);
            }
        }
    }
    sum
}

/// The counts' line, and each piece's declines as a table.
fn log_counts(mode: Mode) -> [Table; PIECES] {
    let total = snapshot();
    let checked = mode == Mode::Check;
    let mut line = Lines::new(format!("visibility ({})", if checked { "check" } else { "native" }));
    let tables = core::array::from_fn(|p| {
        let t = &total[p];
        let keys: Vec<_> = REASONS
            .iter()
            .filter_map(|&(reason, what, cls)| {
                let calls = t[FIRST_REASON + reason as usize];
                (calls != 0).then_some(Key { why: Why { what, cls }, calls, records: calls, captured: 0 })
            })
            .collect();
        let declined = keys.iter().map(|key| key.calls).sum::<i64>();
        let (native, mismatch, unchecked) = (t[NATIVE], t[MISMATCH], t[UNCHECKED]);
        let compared = t[COMPARED] + mismatch;
        let calls = native + compared + unchecked + declined;
        let mut part = format!(" {}: calls {calls} (native {native}, declined {declined})", NAMES[p]);
        if checked {
            part += &format!(", compared {compared}, not compared {unchecked}, MISMATCHES {mismatch}");
        }
        line.push(&part);
        Table { calls, records: calls, declined, lifted: declined, keys }
    });
    line.end("");
    tables
}

/// At the close: the line, and each piece's declines.
pub(crate) fn end(mode: Mode) {
    for (table, name) in log_counts(mode).iter().zip(NAMES) {
        table.log(&format!("visibility declines {name}"));
    }
}

#[cfg(test)]
pub(crate) fn reset() {
    TOTALS.reset();
    LOCAL.with(|thread| {
        for row in thread.slots.iter() {
            for count in row {
                count.store(0, Relaxed);
            }
        }
        thread.until_report.set(FLUSH_CALLS);
    });
}
