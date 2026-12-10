//! The pose evaluator's stretches in `f_801d99a0`, the bone-modifier routine (`kernels/anim_pose.c`): its four
//! driver-list sums and its two descendant scans, each hooked at the block that sets its loop up (a `jump` site to the
//! loop's single way out), so a hook runs once a pass, never once a turn of the loop.
//!
//! Wired: sum b alone ([`WIRED`]). The production-hook timing (ns a pass, against main's lift) found sum a slower
//! (430.49 against 419.93), sum d slower (447.09 against 399.03), scan e slower (302.91 against 148.49) and scan f
//! slower (302.82 against 169.07); sum c was not timed. Those five are left unwired: no site rows, nothing installed.
//! Their hooks below stay, tested on the stand-in host, for a later rewrite.
//!
//! - **The sum** (`animation.poseSumA` to `D`): at the site the routine has the modifier state in x19, the driver list
//!   in x24 and the pass's driver count in w0. The kernel sums the drivers' curves and returns the fills' runs (a
//!   bone's three angle inputs and its cache flag byte); the hook stores them in order, then sets what the rest of the
//!   routine reads of what the loop and its skipped set-up leave: the sum's register (v14 at the first two, v8 at the
//!   last two; the float in its low 32 bits, the rest zero) and the set-up's constants still read after the way out
//!   ([`crate::layout::SUMS`]). Every other register the loop writes is written again before it is read after the way
//!   out, and so are the condition flags and the loop's stack temporaries
//!   (docs/dev/reference/native-animation/README.md says how that was found).
//! - **The scan** (`animation.poseScanE`, `F`): the skeleton, the first bone visited (64-bit, signed) and the
//!   hierarchy's id count (32-bit) in the registers [`crate::layout::SCANS`] names. The kernel returns the flag bytes
//!   that become "model transform stale" and the skeleton's "all current" byte; the hook stores them and sets no
//!   register (the scan writes only scratch registers that the code at the way out writes before reading).
//!
//! The sum runs behind the float-mode gate ([`crate::gate_open`]), FZ as the guest thread has it; the scan has no
//! float operation and no gate. A kernel reads guest memory only through the host's range check (it asks only for
//! pages the loop itself reads on that call), never writes it, and declines a call whose reads or runs meet the
//! loop's own stack (`[sp - 4096, sp + 0x2c0)`); every run is accepted by [`crate::store`] (in the window, outside the
//! game's image) before any is stored, or the call runs lifted.
//!
//! Check mode: the answer waits ([`PENDING`]), the lifted loop runs, and at the way out (`animation.poseSumAEnd` and
//! the rest, `before` sites installed only in check mode) everything the rest of the routine reads is compared with
//! it: every byte of the regions the loop may write, found from the call's inputs (a sum: the state's cache records
//! and cache flag bytes; a scan: the skeleton's flag bytes and its "all current" byte), with the answer laid over
//! their bytes at the site; the registers the hook sets; the low 32 bits of the vector registers that live through
//! the loop; the integer registers the rest of the routine reads (all as at the site: the loop writes none of them);
//! FPCR and FPSR. An answer whose way out never comes (a second entry first), or that has no way out to wait for (the
//! build places none), is counted as not compared.

use core::cell::RefCell;
use core::ffi::c_int;
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

use game_sites::{SiteCx, SiteId};
use host_sys::ctx::Ctx;
use native_hook::Regs;
use native_hook::check::kept_diff;
use native_hook::mem::mark;
use native_hook::regs::lo64;

use crate::ffi::{self, PoseScanCall, PoseSumCall, PoseWrite};
use crate::layout::{
    CACHE_RECORD, POSE_CHECK_MAX, POSE_SCAN_CODE, POSE_SUM_CODE, SCAN_LIVE_X, SCAN_THROUGH_V, SCANS, SKEL_CURRENT,
    SKEL_FLAGS, SKEL_FLAGS_N, STATE_CACHE, STATE_CACHE_N, STATE_FLAGS, STATE_FLAGS_N, SUM_LIVE_X, SUMS, SumSite,
};
use crate::stats::{self, Piece, Reason, S};
use crate::whole::peek;
use crate::{Mode, ab_off, gate_open};

/// The runs one call may return: the sum needs two a filled bone; the scan one a 12 flag bytes and one more (350 for
/// 4,096 bones). A call that needs more runs lifted (the kernel's `room`).
pub(crate) const ROOM: usize = 512;

/// The sum's kernel: the call; its sum's bits, its runs' count and its reason; 1 done.
pub(crate) type SumKernel = fn(&PoseSumCall, &mut u32, &mut u32, &mut c_int) -> c_int;
/// The scan's kernel: the call; its runs' count and its reason; 1 done.
pub(crate) type ScanKernel = fn(&PoseScanCall, &mut u32, &mut c_int) -> c_int;

/// `kernels/anim_pose.c`'s sum.
pub(crate) fn real_sum(call: &PoseSumCall, sum: &mut u32, n: &mut u32, why: &mut c_int) -> c_int {
    // SAFETY: the kernel reads guest memory only through the call's resolver, writes `room` runs at most and its
    // three results.
    unsafe { ffi::anim_pose_driver_sum(call, sum, n, why) }
}

/// `kernels/anim_pose.c`'s scan.
pub(crate) fn real_scan(call: &PoseScanCall, n: &mut u32, why: &mut c_int) -> c_int {
    // SAFETY: as in `real_sum`.
    unsafe { ffi::anim_pose_descendant_scan(call, n, why) }
}

#[cfg(test)]
thread_local! {
    pub(crate) static KERNELS: core::cell::Cell<(SumKernel, ScanKernel)> =
        const { core::cell::Cell::new((real_sum, real_scan)) };
}

fn kernels() -> (SumKernel, ScanKernel) {
    #[cfg(test)]
    {
        KERNELS.get()
    }
    #[cfg(not(test))]
    {
        (real_sum, real_scan)
    }
}

/// The kernels' read resolver: the host pointer of `[a, a + n)` by the host's range check alone, or null. (The sites
/// are inside the routine, after its prologue: no whole function's frame is pending.)
extern "C" fn pose_range(a: u64, n: u64) -> *const u8 {
    native_hook::mem::host(a, n).map_or(core::ptr::null(), <*mut u8>::cast_const)
}

/// Check mode's answer, waiting for the way out: which site, the registers as the hook would leave them, and each
/// region the loop may write as the answer would leave it.
pub(crate) struct Want {
    site: usize,
    regs: Regs,
    regions: Vec<(u64, Vec<u8>)>,
}

thread_local! {
    /// The thread's runs.
    static RUNS: RefCell<Box<[PoseWrite]>> = RefCell::new(vec![PoseWrite::default(); ROOM].into());
    /// Check mode: the answer waiting at its loop's way out.
    pub(crate) static PENDING: RefCell<Option<Box<Want>>> = const { RefCell::new(None) };
}

/// The six sites, as [`PENDING`] and [`ENDS_MISSING`] number them: the four sums, then the two scans.
const SITES: usize = 6;

/// Check mode: the way-out sites this build does not place, a bit each (said in the start line; an answer there is
/// not compared).
pub(crate) static ENDS_MISSING: AtomicU8 = AtomicU8::new(0);

/// The way-out site of site `i`.
pub(crate) const END_NAMES: [&str; SITES] = [
    "animation.poseSumAEnd",
    "animation.poseSumBEnd",
    "animation.poseSumCEnd",
    "animation.poseSumDEnd",
    "animation.poseScanEEnd",
    "animation.poseScanFEnd",
];

/// The sites wired, a bit each as [`ENDS_MISSING`] numbers them: sum b alone (`animation.poseSumB`, 445.21 against
/// main's 457.52 ns a pass). The others are slower than main's lift, or not timed (sum c), and left unwired: no site
/// rows, nothing installed (`crate::UNWIRED_POSE`).
pub(crate) const WIRED: u8 = 1 << 1;

/// Which wired way-out sites this build's lift did not place (the build's site table, not the rows' presence in the
/// host's).
pub(crate) fn ends_missing() -> u8 {
    let mut m = 0u8;
    for (i, n) in END_NAMES.iter().enumerate().filter(|&(i, _)| WIRED >> i & 1 != 0) {
        if SiteId::by_name(n).is_none() || game_sites::placed_in_build(n) != Some(true) {
            m |= 1 << i;
        }
    }
    m
}

fn piece_of(site: usize) -> Piece {
    if site < SUMS.len() { Piece::PoseSum } else { Piece::PoseScan }
}

/// The kernel's runs, every one accepted by [`crate::store`] (in the window, none in the game's image), or why not.
fn accepted(runs: &[PoseWrite], n: u32) -> Result<&[PoseWrite], Reason> {
    let runs = runs.get(..n as usize).ok_or(Reason::Kernel(-1))?;
    for w in runs {
        if !(1..=12).contains(&w.n) {
            return Err(Reason::Kernel(-1));
        }
        if crate::store(w.at, u64::from(w.n)).is_null() {
            return Err(Reason::Output);
        }
    }
    Ok(runs)
}

/// The runs stored in order, each marked.
fn store_runs(runs: &[PoseWrite]) {
    for w in runs {
        let n = w.n as usize;
        // (accepted above: in the window)
        if let Some(p) = native_hook::mem::host(w.at, n as u64) {
            // SAFETY: `p` is the host pointer of the n guest bytes at `w.at`; the run's bytes are the hook's own.
            unsafe { core::ptr::copy_nonoverlapping(w.bytes.as_ptr(), p, n) };
            mark(w.at, n as u64);
        }
    }
}

/// The sum's kernel on the registers of `c` at site `s`: its sum's bits and its runs, or why the loop runs lifted
/// (first: the routine's code not the game's own).
fn sum_answer<'r>(s: &SumSite, c: &Ctx, runs: &'r mut [PoseWrite]) -> Result<(u32, &'r [PoseWrite]), Reason> {
    if !POSE_SUM_CODE.is_stock() {
        return Err(Reason::Patched);
    }
    if !gate_open(c.fpcr) {
        return Err(Reason::Gate);
    }
    let call = PoseSumCall {
        state: c.x[s.state_x],
        list: c.x[s.list_x],
        count: c.x[s.count_x] as u32,
        fz: crate::fz(c.fpcr),
        stack: c.x[31],
        range: pose_range,
        store: crate::store_ok,
        writes: runs.as_mut_ptr(),
        room: runs.len() as u32,
    };
    let (mut sum, mut n, mut why) = (0u32, 0u32, 0 as c_int);
    // (at the float control its proof had: native_hook::fp)
    if native_hook::fp::at_game_fz(call.fz != 0, || (kernels().0)(&call, &mut sum, &mut n, &mut why)) == 0 {
        return Err(Reason::Kernel(why));
    }
    Ok((sum, accepted(runs, n)?))
}

/// The scan's kernel on the registers of `c` at scan `i`: its runs, or why the loop runs lifted.
fn scan_answer<'r>(i: usize, c: &Ctx, runs: &'r mut [PoseWrite]) -> Result<&'r [PoseWrite], Reason> {
    if !POSE_SCAN_CODE.is_stock() {
        return Err(Reason::Patched);
    }
    let s = &SCANS[i];
    let call = PoseScanCall {
        skeleton: c.x[s.skeleton_x],
        first: c.x[s.first_x] as i64,
        count: c.x[s.count_x] as u32,
        stack: c.x[31],
        range: pose_range,
        store: crate::store_ok,
        writes: runs.as_mut_ptr(),
        room: runs.len() as u32,
    };
    let (mut n, mut why) = (0u32, 0 as c_int);
    if native_hook::fp::at_game_fz(crate::fz(c.fpcr) != 0, || (kernels().1)(&call, &mut n, &mut why)) == 0 {
        return Err(Reason::Kernel(why));
    }
    accepted(runs, n)
}

/// The registers the sum's hook hands back at the way out: the sum, the set-up's constants.
fn sum_regs(s: &SumSite, sum: u32, v: &mut [[u64; 2]; 32]) {
    v[s.sum_v] = [u64::from(sum), 0];
    for &(r, l) in s.set {
        v[r] = [lo64(l[0], l[1]), lo64(l[2], l[3])];
    }
}

/// A plain call at site `i` (the sums 0 to 3, the scans 4 and 5): non-zero, the loop done.
fn on_site(cx: &mut SiteCx<'_, '_>, i: usize) -> i32 {
    let mode = crate::mode_at_call();
    if mode == Mode::Off {
        return 0;
    }
    let c = crate::ctx(cx);
    let k = piece_of(i);
    if mode == Mode::Check {
        stats::count(k, S::Calls, 1);
        check(c, i);
        // (the lifted loop runs; its way out compares)
        return 0;
    }
    if ab_off() {
        return stats::plain_done(k, Err(Reason::Ab));
    }
    let done = RUNS.with_borrow_mut(|runs| {
        // SAFETY: the running hook's context; read and written while nothing else uses it.
        let c = unsafe { &mut *c };
        if let Some(s) = SUMS.get(i) {
            let (sum, w) = sum_answer(s, c, runs)?;
            store_runs(w);
            sum_regs(s, sum, &mut c.vreg);
        } else {
            store_runs(scan_answer(i - SUMS.len(), c, runs)?);
        }
        Ok(())
    });
    stats::plain_done(k, done)
}

/// The regions a sum at state `state` may write (its cache records and cache flag bytes), or a scan of skeleton
/// `skel` (its flag bytes and "all current" byte), from those inputs, never from the answer: `(address, bytes)`; a
/// count's element 0 is in when the count is 0 (an index out of range reads and writes element 0). `None` when a
/// region is larger than check mode copies.
fn regions(site: usize, base: u64) -> Option<Vec<(u64, u64)>> {
    let field = |n_at: u64, at: u64, size: u64| -> Option<Option<(u64, u64)>> {
        let (Some(n), Some(a)) = (peek::<4>(base.wrapping_add(n_at)), peek::<8>(base.wrapping_add(at))) else {
            // (not readable: the loop cannot write through it either)
            return Some(None);
        };
        let n = u64::from(u32::from_le_bytes(n)).max(1);
        (n <= POSE_CHECK_MAX).then(|| Some((u64::from_le_bytes(a), n * size)))
    };
    let mut out = Vec::new();
    if site < SUMS.len() {
        out.extend(field(STATE_CACHE_N, STATE_CACHE, CACHE_RECORD)?);
        out.extend(field(STATE_FLAGS_N, STATE_FLAGS, 1)?);
    } else {
        out.extend(field(SKEL_FLAGS_N, SKEL_FLAGS, 1)?);
        out.push((base.wrapping_add(SKEL_CURRENT), 1));
    }
    Some(out)
}

/// Check mode at site `i`: the kernel's answer and the regions' expected bytes, waiting for the way out.
fn check(c: *mut Ctx, i: usize) {
    let k = piece_of(i);
    if let Some(left) = PENDING.take() {
        // (an answer left by a loop that did not reach its way out: not compared)
        let lk = piece_of(left.site);
        stats::count(lk, S::Pending, -1);
        stats::count(lk, S::Unchecked, 1);
    }
    let want = RUNS.with_borrow_mut(|runs| {
        // SAFETY: the running hook's context; read while nothing writes it.
        let cr = unsafe { &*c };
        // SAFETY: as above.
        let mut regs = unsafe { Regs::load(c) };
        let (w, base) = if let Some(s) = SUMS.get(i) {
            let (sum, w) = sum_answer(s, cr, runs)?;
            sum_regs(s, sum, &mut regs.v);
            (w, cr.x[s.state_x])
        } else {
            (scan_answer(i - SUMS.len(), cr, runs)?, cr.x[SCANS[i - SUMS.len()].skeleton_x])
        };
        // the regions from the inputs, their bytes now, the answer's runs laid over them in order (a run outside them
        // is a region of its own: the lifted loop leaves its bytes as they are, so it shows)
        let Some(mut list) = regions(i, base) else { return Ok(None) };
        for r in w {
            let (at, n) = (r.at, u64::from(r.n));
            if !list.iter().any(|&(a, len)| a <= at && at + n <= a.wrapping_add(len)) {
                list.push((at, n));
            }
        }
        let mut out = Vec::with_capacity(list.len());
        for (at, len) in list {
            let mut b = vec![0u8; len as usize];
            if !host_sys::mem::copy_out(at, &mut b) {
                if w.iter().any(|r| native_hook::mem::overlaps(r.at, u64::from(r.n), at, len)) {
                    return Ok(None);
                }
                continue;
            }
            for r in w {
                for j in 0..u64::from(r.n) {
                    let p = r.at.wrapping_add(j);
                    if p.wrapping_sub(at) < len {
                        b[p.wrapping_sub(at) as usize] = r.bytes[j as usize];
                    }
                }
            }
            out.push((at, b));
        }
        Ok::<_, Reason>(Some(Box::new(Want { site: i, regs, regions: out })))
    });
    match want {
        Ok(w) => {
            stats::count(k, S::Native, 1);
            match w {
                Some(w) if ENDS_MISSING.load(Relaxed) >> i & 1 == 0 => {
                    stats::count(k, S::Pending, 1);
                    PENDING.set(Some(w));
                    // (published now: the call is whole, its answer waiting; the way out counts its compare)
                    stats::commit();
                }
                _ => {
                    // (no way out placed to compare at, or a region too large to copy)
                    stats::count(k, S::Unchecked, 1);
                    stats::call_done();
                }
            }
        }
        Err(r) => {
            stats::lifted(k, r);
            stats::call_done();
        }
    }
}

/// The first low 32 bits of the vector registers `through` the lifted loop left otherwise than the answer would.
fn through_diff(want: &Regs, got: &Regs, through: &[usize]) -> Option<String> {
    through
        .iter()
        .find(|&&r| want.v[r][0] as u32 != got.v[r][0] as u32)
        .map(|&r| format!("the low 32 bits of v{r} host {:08x} lifted {:08x}", want.v[r][0] as u32, got.v[r][0] as u32))
}

/// Check mode at the way out of site `i` (installed only in check mode): the waiting answer against the lifted loop.
fn on_end(cx: &mut SiteCx<'_, '_>, i: usize) -> i32 {
    let Some(want) = PENDING.take() else { return 0 };
    let k = piece_of(want.site);
    stats::count(k, S::Pending, -1);
    if want.site != i {
        // (an answer of another loop, whose way out did not come: not compared)
        stats::count(k, S::Unchecked, 1);
        stats::call_done();
        return 0;
    }
    let got = Regs::of(cx);
    stats::count(k, S::Checked, 1);
    let w = &want.regs;
    let memory = || {
        for (at, b) in &want.regions {
            let mut now = vec![0u8; b.len()];
            if !host_sys::mem::copy_out(*at, &mut now) {
                return Some(format!("{at:#x}: unreadable after the lifted loop"));
            }
            if let Some(j) = (0..now.len()).find(|&j| now[j] != b[j]) {
                return Some(format!("the byte at {:#x}: host {:02x} lifted {:02x}", at + j as u64, b[j], now[j]));
            }
        }
        None
    };
    let (xs, vs, through): (u32, u32, &[usize]) = match SUMS.get(i) {
        Some(s) => (SUM_LIVE_X, s.set.iter().fold(1 << s.sum_v, |m, &(r, _)| m | 1 << r), s.through_v),
        None => (SCAN_LIVE_X[i - SUMS.len()], 0, SCAN_THROUGH_V[i - SUMS.len()]),
    };
    let fpcr = || (w.fpcr != got.fpcr).then(|| format!("FPCR host {:#x} lifted {:#x}", w.fpcr, got.fpcr));
    if let Some(what) =
        memory().or_else(|| kept_diff(w, &got, xs, vs)).or_else(|| through_diff(w, &got, through)).or_else(fpcr)
    {
        stats::mismatch(k, &format!("{}: {what}", SITE_NAMES[i]));
    }
    stats::call_done();
    0
}

/// The six sites (the jumps).
pub(crate) const SITE_NAMES: [&str; SITES] =
    [SUMS[0].name, SUMS[1].name, SUMS[2].name, SUMS[3].name, SCANS[0].name, SCANS[1].name];

/// `animation.poseSumA` (a jump to the loop's way out: non-zero, the loop done).
pub(crate) fn on_sum_a(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_site(cx, 0)
}
/// `animation.poseSumB`.
pub(crate) fn on_sum_b(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_site(cx, 1)
}
/// `animation.poseSumC`.
pub(crate) fn on_sum_c(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_site(cx, 2)
}
/// `animation.poseSumD`.
pub(crate) fn on_sum_d(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_site(cx, 3)
}
/// `animation.poseScanE`.
pub(crate) fn on_scan_e(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_site(cx, 4)
}
/// `animation.poseScanF`.
pub(crate) fn on_scan_f(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_site(cx, 5)
}

/// `animation.poseSumAEnd` (check mode only).
pub(crate) fn on_sum_a_end(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_end(cx, 0)
}
/// `animation.poseSumBEnd`.
pub(crate) fn on_sum_b_end(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_end(cx, 1)
}
/// `animation.poseSumCEnd`.
pub(crate) fn on_sum_c_end(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_end(cx, 2)
}
/// `animation.poseSumDEnd`.
pub(crate) fn on_sum_d_end(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_end(cx, 3)
}
/// `animation.poseScanEEnd`.
pub(crate) fn on_scan_e_end(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_end(cx, 4)
}
/// `animation.poseScanFEnd`.
pub(crate) fn on_scan_f_end(cx: &mut SiteCx<'_, '_>) -> i32 {
    on_end(cx, 5)
}
