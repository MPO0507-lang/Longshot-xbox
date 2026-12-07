//! `HOS_NATIVE_VISIBILITY`: two stretches of the game's per-model visibility job (f_8009bb80) on host code, bit for
//! bit. On by default; `HOS_NATIVE_VISIBILITY=0` runs them lifted.
//!
//! | piece | site | what |
//! |---|---|---|
//! | occlusion boxes | `visibility.occBoxes` | the box loop: each box of a part tested against the view's culling volume and the occlusion grids, a run record written for each run of visible boxes (`kernels/vis_occloops.c`, `vis_occ_boxes`) |
//! | frame records | `visibility.occRecords` | the job's 33 per-pass records in its frame set to their starting state (`vis_occ_records`) |
//!
//! Each is a `jump` site at the stretch's way in, to its way out (game/sites/sites.toml): a non-zero answer means the
//! stretch is done and the job goes on at the way out. What a hook hands back is what the job reads after the way
//! out, and nothing else:
//!
//! - the box loop: the run records at the cursor, the cursor after them in the frame's cursor slot (only when a record
//!   was written), and x6, the frame word the loop leaves there (reloaded from the frame at the end of every box's
//!   turn). The way out loads the loop's other registers back from the frame; x19, x24, x29, SP, v8 and v9 pass
//!   through the loop unchanged; no flag is read before it is set again.
//! - the frame records: the records' bytes, and x8, the loop's counter, which ends at 0.
//!
//! FPSR is left as it is: the lift raises none of its cumulative flags, and neither kernel reports one. The box loop's
//! kernel takes FPCR at its default but FZ (the float-mode gate), FZ as the guest has it, and runs at MXCSR's default
//! word (`native_hook::fp::at_default`); the frame records have no float operation. A call the kernel cannot prove
//! exact is declined: nothing is written, and the lifted stretch runs.
//!
//! - `HOS_NATIVE_VISIBILITY=0`: no callback is installed: every call runs lifted.
//! - unset or `1`: each call on the host where the kernel gives the game's bits, the rest lifted. `HOS_AB` may flip it.
//! - `check`: the kernel into copies of every byte the stretch can write (the regions are made from the call's
//!   inputs: the run records' room for every record the count allows and the cursor slot; the frame records whole),
//!   then the lifted stretch for real, then both compared at the way out (`visibility.occBoxesEnd`,
//!   `visibility.occRecordsEnd`, installed only in check mode): the bytes, the registers the job reads after it, and
//!   FPSR. The lifted result is the one kept. Slow: for a look in the game.
//!
//! A code mod's ExeFS patch that writes a byte of a stretch's code (or of the box test the box loop calls, whose work
//! its kernel absorbs) leaves that stretch lifted ([`native_hook::Stock`]).

#[cfg(test)]
use core::cell::Cell;
use core::cell::RefCell;
use core::ffi::{c_int, c_void};
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

use game_sites::{SiteCx, SiteFn, SiteId};
use native_hook::{Mode, Regs, Stock, fp, mem, regs};

use crate::layout::{
    OCC_BOXES, OCC_BOXES_CODE, OCC_BOXES_LIVE_V, OCC_BOXES_LIVE_X, OCC_COUNT, OCC_CURSOR, OCC_FLAGS_CELL, OCC_HALF,
    OCC_INDEX, OCC_PROJECTION, OCC_RECORD_BYTES, OCC_RECORD_SPANS, OCC_RECORDS, OCC_RECORDS_AT, OCC_RECORDS_CODE,
    OCC_RECORDS_COUNTER, OCC_RECORDS_SCRATCH_X, OCC_RELOAD, OCC_RELOAD_REG, OCC_SLOTS, OCC_SLOTS_END, OCC_TAG,
    OCC_VIEW, OCC_VOLUME, OCC_VOLUME_SLOT, VIEW_PROJECTION,
};
use crate::occ_stats::{self as stats, Outcome, Piece, Reason};

const SWITCH: &str = "HOS_NATIVE_VISIBILITY";

// ---- the kernels' interface (kernels/vis_occloops.h) ----

type Resolve = unsafe extern "C" fn(u64, u64) -> *const c_void;

/// `VisOccBoxesCall`.
#[repr(C)]
pub(crate) struct BoxesCall {
    pub view: u64,
    pub volume: u64,
    pub boxes: u64,
    pub flags_cell: u64,
    pub cursor: u64,
    pub frame: u64,
    pub count: u32,
    pub half: u32,
    pub tag: u16,
    pub fz: c_int,
    pub range: Resolve,
    pub store: Resolve,
}

/// `VisOccBoxesOut`.
#[repr(C)]
pub(crate) struct BoxesOut {
    pub runs: u32,
    pub cursor: u64,
    pub records: *mut u8,
}

/// The bytes of the frame records.
pub(crate) const RECORDS_BYTES: usize = OCC_RECORDS * OCC_RECORD_BYTES;

/// `VisOccRecordsOut`.
#[repr(C)]
pub(crate) struct RecordsOut {
    pub bytes: [u8; RECORDS_BYTES],
}

/// A run record's bytes.
const RUN_BYTES: u64 = 6;
/// The most run records a call can write: runs are separated by at least one box that is not visible.
fn max_runs(count: u32) -> u64 {
    u64::from(count).div_ceil(2)
}
/// The room for the run records of the most boxes a part has (65535).
const SINK_BYTES: usize = 6 * 32768;

pub(crate) type BoxesKernel = unsafe extern "C" fn(*const BoxesCall, *mut BoxesOut, *mut c_int) -> c_int;
pub(crate) type RecordsKernel = unsafe extern "C" fn(*mut RecordsOut) -> c_int;

unsafe extern "C" {
    pub(crate) fn vis_occ_boxes(call: *const BoxesCall, out: *mut BoxesOut, why: *mut c_int) -> c_int;
    pub(crate) fn vis_occ_records(out: *mut RecordsOut) -> c_int;
}

#[cfg(test)]
thread_local! {
    /// The kernels the hooks run: a test swaps in a broken one (the planted fault).
    pub(crate) static TEST_KERNELS: Cell<(BoxesKernel, RecordsKernel)> =
        const { Cell::new((vis_occ_boxes as BoxesKernel, vis_occ_records as RecordsKernel)) };
}

fn kernels() -> (BoxesKernel, RecordsKernel) {
    #[cfg(not(test))]
    return (vis_occ_boxes, vis_occ_records);
    #[cfg(test)]
    TEST_KERNELS.get()
}

/// The kernel's reads: the host pointer of guest `[a, a + n)`, null when any of it is outside guest memory.
unsafe extern "C" fn guest_range(a: u64, n: u64) -> *const c_void {
    mem::host(a, n).map_or(core::ptr::null(), |p| p.cast_const().cast())
}

/// The kernel's writes: the host pointer of guest `[a, a + n)` when the hook may store there (guest memory, none of
/// it in the game's image), else null.
unsafe extern "C" fn guest_store(a: u64, n: u64) -> *const c_void {
    store_ptr(a, n).map_or(core::ptr::null(), |p| p.cast_const().cast())
}

fn store_ptr(a: u64, n: u64) -> Option<*mut u8> {
    let (base, end) = host_sys::info::image_span();
    let main = host_sys::info::main_image();
    if mem::overlaps(a, n, base, end.wrapping_sub(base)) || mem::overlaps(a, n, main.base, main.size) {
        return None;
    }
    mem::host(a, n)
}

// ---- the switch ----

/// `HOS_NATIVE_VISIBILITY` as read (bit 7: its start line not yet logged; 0xff: not read).
pub(crate) static MODE: AtomicU8 = AtomicU8::new(0xff);
const UNLOGGED: u8 = 0x80;

fn mode_bits() -> u8 {
    let m = MODE.load(Relaxed);
    if m != 0xff {
        return m;
    }
    let read = native_hook::read_mode(SWITCH) as u8 | UNLOGGED;
    match MODE.compare_exchange(0xff, read, Relaxed, Relaxed) {
        Ok(_) => read,
        Err(now) => now,
    }
}

fn mode_of(bits: u8) -> Mode {
    match bits & !UNLOGGED {
        0 => Mode::Off,
        1 => Mode::On,
        _ => Mode::Check,
    }
}

/// `HOS_NATIVE_VISIBILITY`, read once.
#[must_use]
pub fn mode() -> Mode {
    mode_of(mode_bits())
}

/// The mode at a hook's call: the first call says it in the log (the callbacks are installed before the log is open).
fn mode_at_call() -> Mode {
    let m = mode_bits();
    if m & UNLOGGED != 0 && MODE.compare_exchange(m, m & !UNLOGGED, Relaxed, Relaxed).is_ok() {
        let mode = mode_of(m);
        if mode != Mode::Off {
            host_sys::log::info(&format!(
                "visibility: the visibility job's box loop and frame records on the host ({SWITCH}{})",
                if mode == Mode::Check {
                    "=check: each call compared with the lifted code, which is kept"
                } else {
                    ", on by default; =0 runs them lifted"
                }
            ));
            if mode == Mode::Check && ENDS.iter().any(|&(site, _)| SiteId::by_name(site).is_none()) {
                host_sys::log::info("visibility: the host has no site for a way out: those calls are not compared");
            }
        }
    }
    mode_of(m)
}

/// `HOS_AB`'s side for the switch: whether the plain path runs lifted now (its one reader).
fn ab_off() -> bool {
    host_sys::paths::ab_value(c"HOS_NATIVE_VISIBILITY", 1) == 0
}

/// The hooks, by site.
const ENGINE: [(&str, SiteFn); 2] =
    [("visibility.occRecords", on_records as SiteFn), ("visibility.occBoxes", on_boxes as SiteFn)];
/// Check mode's compares, at the ways out.
const ENDS: [(&str, SiteFn); 2] =
    [("visibility.occRecordsEnd", on_records_end as SiteFn), ("visibility.occBoxesEnd", on_boxes_end as SiteFn)];

/// The engine callbacks, by site: none with `HOS_NATIVE_VISIBILITY=0`; the ways out's (check mode's compares) only in
/// check mode. Called once at start (`game_core::engine::install`).
#[must_use]
pub fn callbacks() -> Vec<(&'static str, SiteFn)> {
    let mut v = Vec::new();
    match mode() {
        Mode::Off => {}
        Mode::On => v.extend_from_slice(&ENGINE),
        Mode::Check => {
            v.extend_from_slice(&ENGINE);
            v.extend_from_slice(&ENDS);
        }
    }
    v
}

/// At the close (the game's shutdown): the last counts, and each piece's declines by reason.
pub fn end() {
    let m = mode();
    if m != Mode::Off {
        stats::end(m);
    }
}

static BOXES_STOCK: Stock = Stock::new(&OCC_BOXES_CODE);
static RECORDS_STOCK: Stock = Stock::new(&OCC_RECORDS_CODE);

/// The stocks' answers forgotten (a test publishes other patch ranges).
#[cfg(test)]
pub(crate) fn forget_stock() {
    BOXES_STOCK.forget();
    RECORDS_STOCK.forget();
}

// ---- the box loop ----

/// A box loop's answer: what the hook stores and hands back.
struct BoxesAnswer {
    sp: u64,
    count: u32,
    /// The cursor passed in, and after the records.
    cursor: u64,
    next: u64,
    runs: u32,
    /// The frame word the loop leaves in x6.
    reload: u32,
}

thread_local! {
    /// The kernel's run records, before they are stored (or, in check mode, applied to the copies).
    static SINK: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The kernel run on the call at the site, into `sink`; nothing written.
fn boxes_answer(cx: &mut SiteCx<'_, '_>, sink: &mut [u8]) -> Result<BoxesAnswer, Reason> {
    if !BOXES_STOCK.is_stock() {
        return Err(Reason::Patched);
    }
    // SAFETY: the context the lifted code handed the running hook; only this guest thread uses its FPCR.
    let fpcr = unsafe { (*regs::ctx(cx)).fpcr };
    if fpcr & regs::FPCR_NOT_PLAIN != 0 {
        return Err(Reason::Fpcr);
    }
    let g = cx.guest();
    let sp = g.sp();
    // (the job's slots the loop reads: every one on a page the loop reads)
    let slots = sp.checked_add(OCC_SLOTS).and_then(|a| mem::span(a, OCC_SLOTS_END - OCC_SLOTS)).ok_or(Reason::Frame)?;
    let slot = |at: u64| slots.ld64((at - OCC_SLOTS) as usize);
    let (view, volume) = (g.x(OCC_VIEW), g.x(OCC_VOLUME));
    // (what the set-up left: the projection pair's slot over this view, the box index at 0, the volume as in its slot)
    if slot(OCC_PROJECTION) != view.wrapping_add(VIEW_PROJECTION)
        || g.w(OCC_INDEX) != 0
        || slot(OCC_VOLUME_SLOT) != volume
    {
        return Err(Reason::SetUp);
    }
    let count = g.x(OCC_COUNT);
    if count == 0 || count > 0xffff {
        return Err(Reason::Count);
    }
    let count = count as u32;
    let cursor = slot(OCC_CURSOR);
    let call = BoxesCall {
        view,
        volume,
        boxes: g.x(OCC_BOXES),
        flags_cell: slot(OCC_FLAGS_CELL),
        cursor,
        frame: sp,
        count,
        half: g.vreg_u64(OCC_HALF) as u32,
        tag: slot(OCC_TAG) as u16,
        fz: ((fpcr >> 24) & 1) as c_int,
        range: guest_range,
        store: guest_store,
    };
    let mut out = BoxesOut { runs: 0, cursor, records: sink.as_mut_ptr() };
    let mut why: c_int = -1;
    let run = kernels().0;
    // SAFETY: the call's resolvers check every guest range the kernel asks for; `records` has room for the most runs
    // of the count (SINK_BYTES); the kernel writes no guest memory. It runs at MXCSR's default word, as proven.
    let done = fp::at_default(|| unsafe { run(&call, &mut out, &mut why) });
    if done == 0 {
        return Err(Reason::kernel(why));
    }
    if u64::from(out.runs) > max_runs(count) || out.cursor != cursor.wrapping_add(RUN_BYTES * u64::from(out.runs)) {
        return Err(Reason::Unknown);
    }
    let reload = slots.ld32((OCC_RELOAD - OCC_SLOTS) as usize);
    Ok(BoxesAnswer { sp, count, cursor, next: out.cursor, runs: out.runs, reload })
}

/// `visibility.occBoxes` (a jump to the loop's way out: non-zero, the host did the loop).
pub(crate) fn on_boxes(cx: &mut SiteCx<'_, '_>) -> i32 {
    match mode_at_call() {
        Mode::Off => 0,
        Mode::On => {
            let outcome = SINK.with_borrow_mut(|sink| {
                if sink.is_empty() {
                    sink.resize(SINK_BYTES, 0);
                }
                if ab_off() {
                    return Outcome::Declined(Reason::Ab);
                }
                match boxes_answer(cx, sink).and_then(|a| store_boxes(cx, &a, sink)) {
                    Ok(()) => Outcome::Native,
                    Err(reason) => Outcome::Declined(reason),
                }
            });
            stats::count(Mode::On, Piece::Boxes, outcome);
            i32::from(outcome == Outcome::Native)
        }
        Mode::Check => {
            check_boxes(cx);
            0
        }
    }
}

/// The answer stored: the run records and the cursor after them (when there is a record), x6.
fn store_boxes(cx: &mut SiteCx<'_, '_>, a: &BoxesAnswer, records: &[u8]) -> Result<(), Reason> {
    if a.runs > 0 {
        let n = RUN_BYTES * u64::from(a.runs);
        let slot = a.sp + OCC_CURSOR;
        let (Some(dst), Some(at)) = (store_ptr(a.cursor, n), store_ptr(slot, 8)) else { return Err(Reason::Store) };
        // SAFETY: both ranges resolved above; `records` holds the kernel's `runs` records.
        unsafe {
            core::ptr::copy_nonoverlapping(records.as_ptr(), dst, n as usize);
            at.cast::<u64>().write_unaligned(a.next.to_le());
        }
        mem::mark(a.cursor, n);
        mem::mark(slot, 8);
    }
    cx.guest().set_x(OCC_RELOAD_REG, u64::from(a.reload));
    Ok(())
}

// ---- the frame records ----

/// `visibility.occRecords` (a jump to the records' way out: non-zero, the host set them).
pub(crate) fn on_records(cx: &mut SiteCx<'_, '_>) -> i32 {
    match mode_at_call() {
        Mode::Off => 0,
        Mode::On => {
            let outcome = if ab_off() {
                Outcome::Declined(Reason::Ab)
            } else {
                match records_plain(cx) {
                    Ok(()) => Outcome::Native,
                    Err(reason) => Outcome::Declined(reason),
                }
            };
            stats::count(Mode::On, Piece::Records, outcome);
            i32::from(outcome == Outcome::Native)
        }
        Mode::Check => {
            check_records(cx);
            0
        }
    }
}

/// The records' kernel run; nothing written.
fn records_answer() -> RecordsOut {
    let mut out = RecordsOut { bytes: [0; RECORDS_BYTES] };
    let run = kernels().1;
    // SAFETY: `out` is a writable local of the kernel's layout. It is always done.
    let _ = unsafe { run(&mut out) };
    out
}

/// The record spans of `out` stored at `dst` (the host pointer of the records' base).
///
/// # Safety
///
/// `dst` is writable for [`RECORDS_BYTES`] bytes.
unsafe fn put_records(dst: *mut u8, out: &RecordsOut) {
    for r in 0..OCC_RECORDS {
        for (lo, hi) in OCC_RECORD_SPANS {
            let at = r * OCC_RECORD_BYTES + lo;
            // SAFETY: inside the records (the caller's).
            unsafe { core::ptr::copy_nonoverlapping(out.bytes.as_ptr().add(at), dst.add(at), hi - lo) };
        }
    }
}

fn records_plain(cx: &mut SiteCx<'_, '_>) -> Result<(), Reason> {
    if !RECORDS_STOCK.is_stock() {
        return Err(Reason::Patched);
    }
    let base = cx.guest().sp().checked_add(OCC_RECORDS_AT).ok_or(Reason::Store)?;
    let dst = store_ptr(base, RECORDS_BYTES as u64).ok_or(Reason::Store)?;
    let out = records_answer();
    // SAFETY: resolved above for the records' bytes.
    unsafe { put_records(dst, &out) };
    mem::mark(base, RECORDS_BYTES as u64);
    cx.guest().set_x(OCC_RECORDS_COUNTER, 0);
    Ok(())
}

// ---- check mode ----

/// A call's answer, waiting at the stretch's way out for the lifted stretch.
struct Pending {
    piece: Piece,
    /// The frame (the way out must be this call's).
    sp: u64,
    /// The regions the stretch can write, from the call's inputs: (guest address, place in `want`, bytes, what).
    parts: Vec<(u64, usize, usize, &'static str)>,
    /// What the regions must hold after the stretch: the guest's bytes at the way in with the answer's writes.
    want: Vec<u8>,
    /// The registers as the answer leaves them; the x registers compared, and the v registers compared in their low
    /// halves or whole.
    regs: Regs,
    xs: u32,
    v_low: u32,
    v_whole: u32,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
    /// Set while a test drops the copies (the copy that cannot be made).
    #[cfg(test)]
    pub(crate) static TEST_NO_COPY: Cell<bool> = const { Cell::new(false) };
}

/// The guest's bytes at `a`, `None` when some of them have no memory behind them now.
fn copy(a: u64, out: &mut [u8]) -> bool {
    #[cfg(test)]
    if TEST_NO_COPY.get() {
        return false;
    }
    host_sys::mem::copy_out(a, out)
}

impl Pending {
    fn new(piece: Piece, sp: u64, regs: Regs) -> Self {
        Self { piece, sp, parts: Vec::new(), want: Vec::new(), regs, xs: 0, v_low: 0, v_whole: 0 }
    }

    /// A region the stretch can write, copied as it is now: `false` when it cannot be read.
    fn region(&mut self, a: u64, n: usize, what: &'static str) -> bool {
        let at = self.want.len();
        self.want.resize(at + n, 0);
        self.parts.push((a, at, n, what));
        copy(a, &mut self.want[at..])
    }

    /// The answer's write of `bytes` at `a`, into every copy it meets.
    fn write(&mut self, a: u64, bytes: &[u8]) {
        for &(pa, at, n, _) in &self.parts {
            let lo = a.max(pa);
            let hi = a.wrapping_add(bytes.len() as u64).min(pa.wrapping_add(n as u64));
            if lo < hi {
                let (from, to, len) = ((lo - a) as usize, at + (lo - pa) as usize, (hi - lo) as usize);
                self.want[to..to + len].copy_from_slice(&bytes[from..from + len]);
            }
        }
    }

    /// The first difference from the lifted stretch's, in words.
    fn diff(&self, got: &Regs) -> Option<String> {
        if let Some(d) = native_hook::check::kept_diff(&self.regs, got, self.xs, self.v_whole) {
            return Some(d);
        }
        for r in (0..32).filter(|&r| self.v_low >> r & 1 != 0) {
            if self.regs.v[r][0] != got.v[r][0] {
                return Some(format!("v{r} low host {:#x} lifted {:#x}", self.regs.v[r][0], got.v[r][0]));
            }
        }
        let mut now = Vec::new();
        for &(a, at, n, what) in &self.parts {
            now.resize(n, 0);
            if !copy(a, &mut now) {
                return Some(format!("{what}: no longer readable"));
            }
            if let Some(i) = (0..n).find(|&i| now[i] != self.want[at + i]) {
                return Some(format!("{what} byte {i}: host {:02x} lifted {:02x}", self.want[at + i], now[i]));
            }
        }
        None
    }
}

/// A call's answer left waiting for its way out, the one before it left (its way out never came: not compared).
fn wait(p: Pending) {
    let piece = p.piece;
    PENDING.set(Some(p));
    stats::count(Mode::Check, piece, Outcome::Pending);
}

fn check_boxes(cx: &mut SiteCx<'_, '_>) {
    let before = Regs::of(cx);
    let answer = SINK.with_borrow_mut(|sink| {
        if sink.is_empty() {
            sink.resize(SINK_BYTES, 0);
        }
        boxes_answer(cx, sink)
    });
    let a = match answer {
        Ok(a) => a,
        Err(reason) => return stats::count(Mode::Check, Piece::Boxes, Outcome::Declined(reason)),
    };
    let mut p = Pending::new(Piece::Boxes, a.sp, before);
    // The regions from the inputs: room at the cursor for every record the count allows, and the cursor slot.
    let room = (RUN_BYTES * max_runs(a.count)) as usize;
    let slot = a.sp + OCC_CURSOR;
    let copied = (a.cursor == 0 || p.region(a.cursor, room, "run records")) && p.region(slot, 8, "cursor slot");
    if !copied {
        return stats::count(Mode::Check, Piece::Boxes, Outcome::Unchecked);
    }
    if a.runs > 0 {
        let n = (RUN_BYTES * u64::from(a.runs)) as usize;
        let records = SINK.with_borrow(|sink| sink[..n].to_vec());
        p.write(a.cursor, &records);
        p.write(slot, &a.next.to_le_bytes());
    }
    p.regs.x[OCC_RELOAD_REG] = u64::from(a.reload);
    p.xs = OCC_BOXES_LIVE_X;
    p.v_low = OCC_BOXES_LIVE_V;
    wait(p);
}

fn check_records(cx: &mut SiteCx<'_, '_>) {
    if !RECORDS_STOCK.is_stock() {
        return stats::count(Mode::Check, Piece::Records, Outcome::Declined(Reason::Patched));
    }
    let before = Regs::of(cx);
    let sp = before.x[31];
    let Some(base) = sp.checked_add(OCC_RECORDS_AT).filter(|&b| store_ptr(b, RECORDS_BYTES as u64).is_some()) else {
        return stats::count(Mode::Check, Piece::Records, Outcome::Declined(Reason::Store));
    };
    let mut p = Pending::new(Piece::Records, sp, before);
    if !p.region(base, RECORDS_BYTES, "frame records") {
        return stats::count(Mode::Check, Piece::Records, Outcome::Unchecked);
    }
    let out = records_answer();
    for r in 0..OCC_RECORDS {
        for (lo, hi) in OCC_RECORD_SPANS {
            let at = r * OCC_RECORD_BYTES + lo;
            p.write(base + at as u64, &out.bytes[at..r * OCC_RECORD_BYTES + hi]);
        }
    }
    p.regs.x[OCC_RECORDS_COUNTER] = 0;
    p.xs = !OCC_RECORDS_SCRATCH_X;
    p.v_whole = u32::MAX;
    wait(p);
}

/// A way out (check mode): the pending answer of `piece` from this frame against the lifted stretch's.
fn finish(cx: &mut SiteCx<'_, '_>, piece: Piece) {
    let sp = cx.guest().sp();
    let Some(p) = PENDING.with_borrow_mut(|p| p.take_if(|p| p.piece == piece && p.sp == sp)) else { return };
    let d = p.diff(&Regs::of(cx));
    if let Some(what) = &d
        && stats::first_report()
    {
        let name = if piece == Piece::Boxes { "occlusion boxes" } else { "frame records" };
        host_sys::log::info(&format!("visibility: {name} MISMATCH (the first; the lifted result kept): {what}"));
    }
    stats::count(Mode::Check, piece, Outcome::Compared { mismatch: d.is_some() });
}

/// `visibility.occBoxesEnd` (check mode only: the compare).
pub(crate) fn on_boxes_end(cx: &mut SiteCx<'_, '_>) -> i32 {
    finish(cx, Piece::Boxes);
    0
}

/// `visibility.occRecordsEnd` (check mode only: the compare).
pub(crate) fn on_records_end(cx: &mut SiteCx<'_, '_>) -> i32 {
    finish(cx, Piece::Records);
    0
}
