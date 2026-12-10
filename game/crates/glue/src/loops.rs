//! The two loops of the routine that files the world's bodies for the frame (kit `loops`): the pair loop, at both of
//! its heads (`glue.pairs`, where every element visits the lanes a lane count gives, and `glue.pairsOther`, where eight
//! lane masks give them), and the item walk, whose kernel stays here unwired.
//!
//! Both loops are left unwired, slower than main's lift (the pair loop 3,240.62 against 1,254.73 ns a pass at
//! `glue.pairs`, 3,510.66 against 1,177.49 at `glue.pairsOther`; the item walk 535 against 510): no site rows, no
//! callback installed. The hooks below are kept, and tested on the stand-in host, for a later rewrite.
//!
//! Each site is at its loop's head, which the loop's back edge reaches too, so the callback runs on every arrival
//! there. The kernel answers for the rest of the loop from the element the loop is at:
//!
//! - done: its stores are in guest memory; the callback answers 1 and the routine goes on after the loop, which reads
//!   none of the loop's registers (of the registers, only x19 to x29 and SP, which the loop leaves as they are);
//! - part: the first `done` elements are done; the callback sets the loop's two registers to element `done` and
//!   answers 0, and the translated loop runs that element from the head (arriving at the head again after it);
//! - declined: nothing stored; the translated loop runs the element.
//!
//! The kernel reads guest memory in place, through the guest window (the host address of guest address 0 and the
//! window's end), and hands its stores to [`publish`] as lists of runs. The list is checked whole before any of it is
//! stored: inside the window and outside the game's loaded image. A list that fails stores nothing and puts back what
//! the call's earlier lists stored (each run's old bytes are kept as it is stored), so the call is declined with
//! guest memory as it was, and the translated loop runs.
//!
//! No float arithmetic: the loops do none, and the kernel reads and changes no float control or status.
//!
//! The routine holds its world's mutex around the pair loop; nothing here takes or releases it.
//!
//! **Check mode** runs the kernel at the head and compares at the way out (`glue.pairsEnd`, before the instruction
//! after the loop, installed only in check mode). The kernel reads guest memory in place and reads back what it stored
//! earlier in the call (the pool's count and free list), so it cannot run into copies: it runs on guest memory, under
//! the routine's mutex as the translated loop does, and every byte it stored is put back from the kept old bytes
//! before the callback returns 0. The prediction is the bytes, after the kernel, of every region the loop can write on
//! that call: the list is made from the call's inputs before the kernel runs (the pool's count and free-list head, the
//! slots from the count to the capacity, the free list's nodes as far as the call can file pairs), never from what the
//! kernel stored, and a kernel store outside it is a mismatch of its own. At the way out the regions are read again,
//! and the registers the rest of the routine reads (x19 to x29, SP), v8 to v15 and FPSR are compared with the head's.
//! A part answer is compared at the head, when the translated loop arrives there at element `done`, with the loop's
//! registers as the part answer would have set them.
use core::{cell::RefCell, ffi::c_void};

use game_sites::SiteCx;
use native_hook::{
    Regs, Stock,
    check::kept_diff,
    mem::{mark, overlaps},
    regs::ctx,
};

use crate::{Piece, layout::loops::*, native_enabled, stats, stats::Decline};

// ---- the kernels' interface: kernels/glue_loops.h ----

/// One run of bytes to store: guest bytes `[at, at + n)` receive `bytes[0, n)` (`GlueRun`).
#[repr(C)]
pub(crate) struct Run {
    at: u64,
    bytes: *const u8,
    n: u32,
}

type Publish = unsafe extern "C" fn(*mut c_void, *const Run, u32);

/// Guest memory as the kernels take it (`GlueMemory`): one flat window, and the stores through `publish`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Memory {
    window: *const u8,
    end: u64,
    publish: Publish,
    ctx: *mut c_void,
}

/// The pair loop from the element it is at (`GluePairsCall`).
#[repr(C)]
pub(crate) struct PairsCall {
    owner: u64,
    layer_cell: u64,
    cell: u64,
    remaining: u64,
    layer: u64,
    lanes: u32,
    pair_seed: u64,
    mem: Memory,
}

/// `GluePairsResult`.
#[repr(C)]
#[derive(Default)]
pub(crate) struct PairsResult {
    why: i32,
    done: u64,
}

/// The item walk from the entry it is at (`GlueItemsCall`).
#[repr(C)]
pub(crate) struct ItemsCall {
    owner: u64,
    entry: u64,
    count: u32,
    slots: u64,
    slot_stride: u32,
    other_cell: u64,
    self_id: u32,
    idle_id: u32,
    style_default: u32,
    code: u32,
    item_seed: u64,
    pair_seed: u64,
    second_pair: i32,
    mem: Memory,
}

/// `GlueItemsResult`.
#[repr(C)]
#[derive(Default)]
pub(crate) struct ItemsResult {
    why: i32,
    done: u32,
    next: u64,
}

// The answers and the reasons (`enum GlueAnswer`, `enum GlueWhy`).
const DECLINED: i32 = 0;
const DONE: i32 = 1;
const PART: i32 = 2;
const WHY_NONE: i32 = 0;
const WHY_ADDRESS: i32 = 1;
const WHY_ALIAS: i32 = 2;
const WHY_COUNT: i32 = 3;
/// Below this guest address the kernels touch nothing (`GLUE_LOW`).
const LOW: u64 = 0x1_0000;

pub(crate) type PairsKernel = unsafe extern "C" fn(*const PairsCall, *mut PairsResult) -> i32;
type ItemsKernel = unsafe extern "C" fn(*const ItemsCall, *mut ItemsResult) -> i32;

unsafe extern "C" {
    fn glue_pairs(call: *const PairsCall, result: *mut PairsResult) -> i32;
    fn glue_items(call: *const ItemsCall, result: *mut ItemsResult) -> i32;
}

#[cfg(test)]
thread_local! {
    /// The pair kernel the hooks call: a test plants a broken one here.
    pub(crate) static PAIRS_KERNEL: core::cell::Cell<PairsKernel> = const { core::cell::Cell::new(glue_pairs) };
}

fn pairs_kernel() -> PairsKernel {
    #[cfg(test)]
    return PAIRS_KERNEL.get();
    #[cfg(not(test))]
    glue_pairs
}

fn items_kernel() -> ItemsKernel {
    glue_items
}

/// The routine's code (layout.rs): a patch of the build anywhere in it leaves both loops translated.
pub(crate) static CODE: Stock = Stock::new(&[(FILE_BODIES, FILE_BODIES_CODE)]);

const PAIRS: Piece = Piece::Pairs;
const ITEMS: Piece = Piece::Items;

// ---- the guest window ----

/// The guest window as the kernels take it: the host address of guest address 0, and the window's end.
#[derive(Clone, Copy)]
struct Window {
    base: usize,
    end: u64,
}

#[cfg(any(test, feature = "fake"))]
thread_local! {
    static TEST_WINDOW: core::cell::Cell<Option<(u64, u64)>> = const { core::cell::Cell::new(None) };
    static STORED: RefCell<Vec<(u64, u32)>> = const { RefCell::new(Vec::new()) };
}

/// On the stand-in host, the runs the hooks stored since the last call, in order (address, length), those put back
/// included: for an offline proof's write set.
#[cfg(any(test, feature = "fake"))]
pub fn take_stored_runs() -> Vec<(u64, u32)> {
    STORED.take()
}

/// On the stand-in host, the window as one mapped range `[at, at + len)` (`None`: the host's own, from guest address
/// 0). The kernels take every address of `[0x10000, at + len)` as the window's, so a test's data stays in the range.
#[cfg(any(test, feature = "fake"))]
pub fn set_test_window(range: Option<(u64, u64)>) {
    TEST_WINDOW.set(range);
}

fn window() -> Option<Window> {
    #[cfg(any(test, feature = "fake"))]
    if let Some((at, len)) = TEST_WINDOW.get() {
        let p = host_sys::mem::range(at, len)?.as_ptr() as usize;
        return Some(Window { base: p.wrapping_sub(at as usize), end: at.checked_add(len)? });
    }
    host_window()
}

/// The host's window: guest address 0's host address, and the end the host's range check gives (found once).
#[cfg(not(any(test, feature = "fake")))]
fn host_window() -> Option<Window> {
    use core::sync::atomic::{
        AtomicU64, AtomicUsize,
        Ordering::{Acquire, Relaxed, Release},
    };
    static BASE: AtomicUsize = AtomicUsize::new(0);
    static END: AtomicU64 = AtomicU64::new(0);
    let end = END.load(Acquire);
    if end != 0 {
        return Some(Window { base: BASE.load(Relaxed), end });
    }
    let w = find_window()?;
    BASE.store(w.base, Relaxed);
    END.store(w.end, Release);
    Some(w)
}

/// The stand-in host's window from guest address 0, asked on every call (each test maps its own).
#[cfg(any(test, feature = "fake"))]
fn host_window() -> Option<Window> {
    find_window()
}

#[cold]
fn find_window() -> Option<Window> {
    let base = host_sys::mem::range(0, 1)?.as_ptr() as usize;
    // The end: the largest n with [0, n) in the window (the range check is monotonic in n).
    let (mut inside, mut outside) = (1_u64, 1_u64 << 48);
    if host_sys::mem::range(0, outside).is_some() {
        return Some(Window { base, end: outside });
    }
    while outside - inside > 1 {
        let mid = inside + (outside - inside) / 2;
        if host_sys::mem::range(0, mid).is_some() {
            inside = mid;
        } else {
            outside = mid;
        }
    }
    Some(Window { base, end: inside })
}

// ---- the stores ----

/// A stored run's old bytes: up to 8 in place, a longer run's in `Store::long`.
struct Saved {
    at: u64,
    n: u32,
    old: [u8; 8],
}

/// What `publish` stores into: the window, the image spans no run may touch, the old bytes of every run stored, and in
/// check mode the regions the routine can write on the call.
struct Store {
    window: Window,
    image: [(u64, u64); 2],
    mark: bool,
    marked: u64,
    regions: Option<Vec<(u64, u64)>>,
    stray: Option<u64>,
    refused: Option<Decline>,
    saved: Vec<Saved>,
    long: Vec<u8>,
}

thread_local! {
    /// The old bytes' lists, kept between calls.
    static KEPT: RefCell<(Vec<Saved>, Vec<u8>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}

impl Store {
    fn new(window: Window, mark: bool) -> Self {
        let (base, end) = host_sys::info::image_span();
        let main = host_sys::info::main_image();
        let (saved, long) = KEPT.with_borrow_mut(core::mem::take);
        Self {
            window,
            image: [(base, end.saturating_sub(base)), (main.base, main.size)],
            mark,
            marked: u64::MAX,
            regions: None,
            stray: None,
            refused: None,
            saved,
            long,
        }
    }

    fn memory(&mut self) -> Memory {
        Memory {
            window: self.window.base as *const u8,
            end: self.window.end,
            publish,
            ctx: core::ptr::from_mut(self).cast(),
        }
    }

    /// The host pointer of guest `at`, for a range checked inside the window.
    fn host(&self, at: u64) -> *mut u8 {
        (self.window.base as *mut u8).wrapping_add(at as usize)
    }

    fn check(&mut self, r: &Run) -> Result<(), Decline> {
        let n = u64::from(r.n);
        let end = self.window.end;
        if n == 0 || r.at < LOW || r.at >= end || n > end - r.at || r.bytes.is_null() {
            return Err(Decline::Kernel);
        }
        if self.image.iter().any(|&(base, len)| len != 0 && overlaps(r.at, n, base, len)) {
            return Err(Decline::Image);
        }
        if let Some(regions) = &self.regions
            && !regions.iter().any(|&(at, len)| r.at >= at && r.at - at <= len && n <= len - (r.at - at))
        {
            self.stray.get_or_insert(r.at);
        }
        Ok(())
    }

    fn store(&mut self, r: &Run) {
        let n = r.n as usize;
        let to = self.host(r.at);
        let mut old = [0; 8];
        // SAFETY: `check` put [at, at + n) inside the window, whose host pages are the guest's for the run; the
        // kernel's bytes are readable for n during the call (the header's contract).
        unsafe {
            if n <= 8 {
                core::ptr::copy_nonoverlapping(to, old.as_mut_ptr(), n);
            } else {
                self.long.extend_from_slice(core::slice::from_raw_parts(to, n));
            }
            core::ptr::copy_nonoverlapping(r.bytes, to, n);
        }
        self.saved.push(Saved { at: r.at, n: r.n, old });
        #[cfg(any(test, feature = "fake"))]
        STORED.with_borrow_mut(|runs| runs.push((r.at, r.n)));
        if self.mark {
            // (a run on the page marked last needs no mark of its own)
            let (first, last) = (r.at >> 12, (r.at + u64::from(r.n) - 1) >> 12);
            if first != self.marked || last != self.marked {
                mark(r.at, u64::from(r.n));
                self.marked = last;
            }
        }
    }

    /// Every run stored on this call put back, the last first.
    fn undo(&mut self) {
        while let Some(s) = self.saved.pop() {
            let n = s.n as usize;
            let to = self.host(s.at);
            // SAFETY: each saved run was stored, so it lies inside the window (`check`).
            unsafe {
                if n <= 8 {
                    core::ptr::copy_nonoverlapping(s.old.as_ptr(), to, n);
                } else {
                    let from = self.long.len() - n;
                    core::ptr::copy_nonoverlapping(self.long.as_ptr().add(from), to, n);
                    self.long.truncate(from);
                }
            }
        }
        self.long.clear();
    }

    fn stored(&self) -> bool {
        !self.saved.is_empty()
    }

    /// The kernel's answer, checked: a refused list, or an answer outside the header's, puts back everything stored.
    fn settle(&mut self, answer: i32, why: i32, done: u64, count: u64) -> Result<Outcome, Decline> {
        let outcome = match (self.refused, answer, why) {
            (Some(why), ..) => Err(why),
            (None, DONE, WHY_NONE) => Ok(Outcome::Done),
            (None, PART, WHY_ADDRESS | WHY_ALIAS) if (1..count).contains(&done) => Ok(Outcome::Part(done)),
            (None, DECLINED, WHY_ADDRESS) if !self.stored() => Err(Decline::Range),
            (None, DECLINED, WHY_ALIAS) if !self.stored() => Err(Decline::LoopAlias),
            (None, DECLINED, WHY_COUNT) if !self.stored() => Err(Decline::LoopCount),
            _ => Err(Decline::Kernel),
        };
        if outcome.is_err() {
            self.undo();
        }
        outcome
    }

    /// The old bytes' lists back for the thread's next call.
    fn finish(mut self) {
        self.saved.clear();
        self.long.clear();
        let lists = (core::mem::take(&mut self.saved), core::mem::take(&mut self.long));
        KEPT.with_borrow_mut(|kept| *kept = lists);
    }
}

/// The kernels' `publish`: the list checked whole, then stored in order; a list that fails stores nothing and puts
/// back the call's earlier lists, and every list after it is dropped.
unsafe extern "C" fn publish(ctx: *mut c_void, runs: *const Run, count: u32) {
    // SAFETY: `ctx` is the running call's `Store` (`Store::memory`), which nothing else borrows while the kernel runs.
    let s = unsafe { &mut *ctx.cast::<Store>() };
    if s.refused.is_some() || count == 0 {
        return;
    }
    // SAFETY: the kernel's list of `count` runs, readable during the call (the header's contract).
    let runs = unsafe { core::slice::from_raw_parts(runs, count as usize) };
    for r in runs {
        if let Err(why) = s.check(r) {
            s.refused = Some(why);
            s.undo();
            return;
        }
    }
    for r in runs {
        s.store(r);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outcome {
    Done,
    Part(u64),
}

// ---- the pair loop ----

/// The lanes a call visits: from the lane count at the one-count head (none when it is negative, else lanes 0 to
/// min(count, 7)), from the eight lane masks at the other (lane `j` when bit 0 of its mask is clear).
fn lanes(x: &[u64; 32], other: bool) -> u32 {
    if other {
        (0..LANES).filter(|&j| x[LANE_MASKS + j] & 1 == 0).fold(0, |m, j| m | 1 << j)
    } else {
        let count = x[LANE_COUNT] as u32 as i32;
        if count < 0 { 0 } else { (2_u32 << count.min(7)) - 1 }
    }
}

fn pairs_call(x: &[u64; 32], other: bool, mem: Memory) -> PairsCall {
    PairsCall {
        owner: x[OWNER],
        layer_cell: x[FRAME_POINTER].wrapping_sub(CURRENT_LAYER_BELOW_FRAME),
        cell: x[CELL],
        remaining: x[CELL_BYTES] >> 3,
        layer: x[LAYER],
        lanes: lanes(x, other),
        pair_seed: x[PAIR_SEED],
        mem,
    }
}

/// Runs the pair kernel on the call the registers give; its outcome with the stores in guest memory, or the reason
/// with guest memory as it was.
fn run_pairs(x: &[u64; 32], fz: bool, other: bool, store: &mut Store) -> Result<(Outcome, u64), Decline> {
    let call = pairs_call(x, other, store.memory());
    let mut result = PairsResult::default();
    let answer = native_hook::fp::at_game_fz(fz, || {
        // SAFETY: the kernel reads only within the window and stores only through `publish`.
        unsafe { pairs_kernel()(&call, &mut result) }
    });
    store.settle(answer, result.why, result.done, call.remaining).map(|o| (o, call.cell))
}

/// The pair loop's head (`glue.pairs`, `OTHER` false; `glue.pairsOther`, true). `AB`: the A/B reader's side is read
/// on each call.
pub(crate) fn pairs<const OTHER: bool, const AB: bool>(cx: &mut SiteCx<'_, '_>) -> i32 {
    if AB && !native_enabled() {
        return 0;
    }
    if !CODE.is_stock() {
        stats::call(PAIRS, Err(Decline::Patched), false, false);
        return 0;
    }
    let Some(w) = window() else {
        stats::call(PAIRS, Err(Decline::Range), false, false);
        return 0;
    };
    let c = ctx(cx);
    // SAFETY: the context the lifted code handed this hook; its registers are this thread's for the call.
    let (x, fz) = unsafe { (&mut (*c).x, (*c).fpcr & (1 << 24) != 0) };
    let mut store = Store::new(w, true);
    let outcome = run_pairs(x, fz, OTHER, &mut store);
    store.finish();
    match outcome {
        Ok((Outcome::Done, _)) => {
            stats::call(PAIRS, Ok(()), false, false);
            1
        }
        Ok((Outcome::Part(done), _)) => {
            x[CELL] = x[CELL].wrapping_add(CELL_STRIDE.wrapping_mul(done));
            x[CELL_BYTES] = x[CELL_BYTES].wrapping_sub(CELL_STRIDE.wrapping_mul(done));
            stats::part(PAIRS);
            0
        }
        Err(why) => {
            stats::call(PAIRS, Err(why), false, false);
            0
        }
    }
}

// ---- check mode ----

/// The registers the rest of the routine reads after the loop: x19 to x29 and SP.
const AFTER: u32 = 0x7ff << 19 | 1 << 31;
/// The v registers compared whole: v8 to v15 (the loop uses none).
const KEPT_V: u32 = 0xff00;
/// A call that could file more pairs than this is not checked.
const MOST_FILINGS: u64 = 1 << 16;

enum Until {
    /// The way out.
    Out,
    /// The loop's head with this element cell.
    Cell(u64),
}

/// A prediction, made at a head and compared where the translated loop gets to. The loop calls nothing and leaves only
/// by its way out, so a guest thread's next arrival at the way out (or at the element of a part answer) is this pass's:
/// a prediction is matched by its guest thread's context alone, and the frame pointer and SP are compared with the
/// rest.
struct Pending {
    context: usize,
    until: Until,
    regs: Regs,
    xs: u32,
    regions: Vec<(u64, Vec<u8>)>,
    stray: Option<u64>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

/// The guest bytes at `at`, read without faulting; zeros when they have no memory behind them, as a translated load
/// would find them on a page it commits on touch.
fn read_or_zeros(at: u64, out: &mut [u8]) {
    if !host_sys::mem::copy_out(at, out) {
        out.fill(0);
    }
}

fn read_u64(at: u64) -> u64 {
    let mut b = [0; 8];
    read_or_zeros(at, &mut b);
    u64::from_le_bytes(b)
}

/// The regions the pair loop can write on the call, from its inputs (the pool's fields and free list as they are now):
/// the pair count and the free-list head, the slots from the count up, and the free list's first nodes, as many as
/// the call can file pairs (at most the room left, and a filing a lane an element).
fn writable(call: &PairsCall) -> Result<Vec<(u64, u64)>, Decline> {
    let lanes = u64::from((call.lanes & 0xff).count_ones());
    if lanes == 0 || !(1..=1 << 31).contains(&call.remaining) {
        return Ok(Vec::new());
    }
    let pool = read_u64(read_u64(call.owner.wrapping_add(POOL_CELL)));
    let counts = read_u64(pool.wrapping_add(PAIR_COUNT));
    let (count, room) = (i64::from(counts as u32 as i32), i64::from((counts >> 32) as u32 as i32));
    if count >= room {
        return Ok(Vec::new());
    }
    let filings = ((room - count) as u64).min(call.remaining.saturating_mul(lanes));
    if filings > MOST_FILINGS {
        return Err(Decline::CheckUnavailable);
    }
    let slots = read_u64(pool.wrapping_add(PAIR_SLOTS));
    let mut regions = vec![
        (pool.wrapping_add(PAIR_COUNT), 4),
        (pool.wrapping_add(PAIR_FREE), 8),
        (slots.wrapping_add((count as u64).wrapping_mul(PAIR_NODE)), filings * PAIR_NODE),
    ];
    let mut node = read_u64(pool.wrapping_add(PAIR_FREE));
    for _ in 0..filings {
        if node == 0 {
            break;
        }
        regions.push((node, PAIR_NODE));
        node = read_u64(node);
    }
    // (a region that wraps past the top of the address space cannot be stored without the routine faulting first)
    regions.retain(|&(at, len)| at.checked_add(len).is_some());
    Ok(regions)
}

/// The regions split at the pages, each piece read on its own (a page with no memory behind it reads as zeros).
fn by_page(regions: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut pages = Vec::with_capacity(regions.len());
    for &(mut at, len) in regions {
        let end = at + len;
        while at < end {
            let to = (at | 0xfff).saturating_add(1).min(end);
            pages.push((at, to - at));
            at = to;
        }
    }
    pages
}

/// Check mode at a pair-loop head: a pending prediction of this guest thread waits for the translated loop; one whose
/// element the loop has reached is compared; otherwise the kernel predicts the rest of the loop. Answers 0.
pub(crate) fn check_pairs<const OTHER: bool>(cx: &mut SiteCx<'_, '_>) -> i32 {
    let context = ctx(cx) as usize;
    let now = Regs::of(cx);
    // (another guest thread's prediction, on this host thread, is dropped: it stays counted as not compared)
    if let Some(p) = PENDING.take()
        && p.context == context
    {
        match p.until {
            Until::Cell(at) if at == now.x[CELL] => compare(p, &now),
            _ => {
                PENDING.set(Some(p));
                stats::covered(PAIRS);
                return 0;
            }
        }
    }
    if !CODE.is_stock() {
        stats::call(PAIRS, Err(Decline::Patched), false, false);
        return 0;
    }
    match predict(context, now, OTHER) {
        Ok(p) => {
            stats::predicted(PAIRS);
            stats::call(PAIRS, Ok(()), false, false);
            PENDING.set(Some(p));
        }
        Err(why) => stats::call(PAIRS, Err(why), false, false),
    }
    0
}

/// The kernel's answer for the rest of the loop, on guest memory, then everything it stored put back.
fn predict(context: usize, mut regs: Regs, other: bool) -> Result<Pending, Decline> {
    let w = window().ok_or(Decline::Range)?;
    let mut store = Store::new(w, false);
    let regions = writable(&pairs_call(&regs.x, other, store.memory()));
    let regions = match regions {
        Ok(regions) => regions,
        Err(why) => {
            store.finish();
            return Err(why);
        }
    };
    store.regions = Some(regions);
    let outcome = run_pairs(&regs.x, regs.fz() != 0, other, &mut store);
    let mut want = Vec::new();
    if outcome.is_ok() {
        for (at, len) in by_page(store.regions.as_deref().unwrap_or_default()) {
            let mut bytes = vec![0; len as usize];
            read_or_zeros(at, &mut bytes);
            want.push((at, bytes));
        }
    }
    store.undo();
    let stray = store.stray;
    store.finish();
    let (outcome, cell) = outcome?;
    let (until, xs) = match outcome {
        Outcome::Done => (Until::Out, AFTER),
        Outcome::Part(done) => {
            regs.x[CELL] = regs.x[CELL].wrapping_add(CELL_STRIDE.wrapping_mul(done));
            regs.x[CELL_BYTES] = regs.x[CELL_BYTES].wrapping_sub(CELL_STRIDE.wrapping_mul(done));
            let lanes = if other { 0xff << LANE_MASKS } else { 1 << LANE_COUNT };
            (
                Until::Cell(cell.wrapping_add(CELL_STRIDE.wrapping_mul(done))),
                AFTER | 1 << LAYER | 1 << CELL | 1 << CELL_BYTES | lanes,
            )
        }
    };
    Ok(Pending { context, until, regs, xs, regions: want, stray })
}

/// Every difference between the prediction and what the translated loop left, logged; the pass counted compared.
fn compare(p: Pending, got: &Regs) {
    let mut differences = Vec::new();
    if let Some(at) = p.stray {
        differences.push(format!("host stored at {at:#x}, outside the regions the loop can write"));
    }
    if let Some(d) = kept_diff(&p.regs, got, p.xs, KEPT_V) {
        differences.push(d);
    }
    for (at, want) in &p.regions {
        let mut now = vec![0; want.len()];
        read_or_zeros(*at, &mut now);
        if let Some(i) = want.iter().zip(&now).position(|(a, b)| a != b) {
            differences.push(format!("byte {:#x}: host {:02x} lifted {:02x}", at + i as u64, want[i], now[i]));
        }
    }
    for d in &differences {
        host_sys::log::info(&format!("glue: pairs check MISMATCH {d}"));
    }
    stats::compared(PAIRS, !differences.is_empty());
}

/// Check mode at the loop's way out (`glue.pairsEnd`): the pending prediction of this guest thread compared. Answers 0.
pub(crate) fn check_out(cx: &mut SiteCx<'_, '_>) -> i32 {
    let context = ctx(cx) as usize;
    if let Some(p) = PENDING.take() {
        if p.context != context {
            // (another guest thread's, on this host thread: left for its own way out)
            PENDING.set(Some(p));
        } else if matches!(p.until, Until::Out) {
            compare(p, &Regs::of(cx));
        }
        // (a part answer whose element the loop never reached: not compared)
    }
    0
}

/// A prediction pending (tests).
#[cfg(test)]
pub(crate) fn pending() -> bool {
    PENDING.with_borrow(Option::is_some)
}

/// Nothing pending (tests).
#[cfg(test)]
pub(crate) fn reset_pending() {
    PENDING.set(None);
}

// ---- the item walk (unwired: slower than main's lift) ----

/// The item walk's head: the kernel's answer for the rest of the walk. No site row installs it.
pub(crate) fn items<const AB: bool>(cx: &mut SiteCx<'_, '_>) -> i32 {
    if AB && !native_enabled() {
        return 0;
    }
    if !CODE.is_stock() {
        stats::call(ITEMS, Err(Decline::Patched), false, false);
        return 0;
    }
    let Some(w) = window() else {
        stats::call(ITEMS, Err(Decline::Range), false, false);
        return 0;
    };
    let c = ctx(cx);
    // SAFETY: as in `pairs`.
    let (x, fz) = unsafe { (&mut (*c).x, (*c).fpcr & (1 << 24) != 0) };
    let mut store = Store::new(w, true);
    let call = ItemsCall {
        owner: x[OWNER],
        entry: x[ENTRY],
        count: x[COUNT] as u32,
        slots: x[SLOTS],
        slot_stride: x[SLOT_STRIDE] as u32,
        other_cell: x[OTHER_BASE].wrapping_add(x[OTHER_INDEX] << 3),
        self_id: x[SELF_ID] as u32,
        idle_id: x[IDLE_ID] as u32,
        style_default: x[STYLE_DEFAULT] as u32,
        code: x[ITEM_CODE] as u32,
        item_seed: x[ITEM_SEED],
        pair_seed: x[PAIR_SEED],
        second_pair: i32::from(x[SECOND_PAIR] & 1 == 0),
        mem: store.memory(),
    };
    let mut result = ItemsResult::default();
    let answer = native_hook::fp::at_game_fz(fz, || {
        // SAFETY: the kernel reads only within the window and stores only through `publish`.
        unsafe { items_kernel()(&call, &mut result) }
    });
    let outcome = store.settle(answer, result.why, u64::from(result.done), u64::from(call.count));
    store.finish();
    match outcome {
        Ok(Outcome::Done) => {
            stats::call(ITEMS, Ok(()), false, false);
            1
        }
        Ok(Outcome::Part(done)) => {
            x[ENTRY] = result.next;
            x[COUNT] = u64::from(call.count - done as u32);
            stats::part(ITEMS);
            0
        }
        Err(why) => {
            stats::call(ITEMS, Err(why), false, false);
            0
        }
    }
}

/// The item walk has no check mode: it is never installed.
pub(crate) fn items_unchecked(_: &mut SiteCx<'_, '_>) -> i32 {
    0
}

#[cfg(test)]
mod tests;
