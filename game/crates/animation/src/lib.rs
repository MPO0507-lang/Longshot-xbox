//! The curves and the bone-matrix hooks run under `HOS_NATIVE_ANIMATION`. The primary part of the model pass runs under
//! `HOS_NATIVE_ANIMATION_PASS`. Both default on. Setting both switches to zero turns off all native animation.
//!
//! The pieces (the kernels are `kernels/anim_*.c`, each written from a behavioural spec:
//! docs/dev/reference/native-animation/):
//!
//! | piece | routine | what | hook |
//! |---|---|---|---|
//! | blend | `f_814f6c60` | one bone's animation result added, weighted, into its blended record (rotation as three angles) | unwired ([`rotations`]) |
//! | blend quat | `f_814f7080` | the same, the rotation a quaternion or three angles | unwired ([`rotations`]) |
//! | rotation rows | `f_814f5430` | one bone's rotation as the three rows of its local matrix | unwired ([`rotations`]) |
//! | curves | `f_814f0620` | one bone's animation curves at a frame: each value, each curve's cache record | entry, can return ([`curves`]) |
//! | palette | the two loops of `f_81500200` | a model's skinning matrix palette | unwired ([`palette`]) |
//! | world | `f_81501180` | the bones' world matrices from their parents | unwired ([`world`]) |
//! | bones | `f_814f9460` | the bones' blended records to their local matrices | entry, can return ([`bones`]) |
//! | model pass | primary part | the primary skeleton groups after the binding observer | jump, compare at the secondary part ([`pass`]) |
//!
//! What a hook hands back: what is read after it, and nothing else. A whole function: the memory it writes and its
//! return value (the rotation rows' 1 in x0; the others return nothing); everything else it leaves (its scratch
//! registers, the flags) is dead at its return: no caller reads one before writing it (docs/dev/reference/
//! native-animation/README.md says how that was found, routine by routine). The palette's loops: the palette, and x10,
//! the one register the rest of `f_81500200` reads of what the loops leave.
//!
//! Each wired hook is a hook site (docs/dev/reference/hooks.md): the `animation.*` rows of `game/sites/sites.toml` (the
//! curves, the bone matrices, the primary pass and its compare site). The callbacks are engine callbacks ([`callbacks`], installed at start by
//! `game_core::engine`). An unwired piece has no site and no callback; its hook is run by the tests alone (the
//! palette's, a jump over the loops, with check mode's compare at their way out).
//!
//! A wired piece answers only when the module reports the expected site and the code spans in [`layout`] are clear
//! of ExeFS writes and placed mod hooks. `native_hook::Stock` caches the result on the first call. A patched span, a
//! mod hook in a span, or missing build metadata leaves every call lifted and counts the decline.
//!
//! - `HOS_NATIVE_ANIMATION=0`: no callback of the pieces above the model pass is installed: every call runs lifted, as
//!   without this (`HOS_NATIVE_ANIMATION_PASS=0` the same for the model pass).
//! - unset or `1`: a call on the host when its kernel can give the game's bits, else lifted. `HOS_AB` may flip either
//!   switch to lifted within a run ([`ab_off`], [`pass_ab_off`]).
//! - `check`: the kernel's answer kept aside, the lifted code run for real, and both compared: a whole function at its
//!   return (every byte of every destination the routine may write, found from its arguments, against the kernel's
//!   answer laid over the entry bytes; x0 where the routine sets or keeps it, the callee-saved registers, FPSR), the
//!   palette's loops at their way out (the palette, x10, the registers that live through them, FPCR, FPSR). The lifted
//!   result is the one kept. Slow: for a look in the game.
//!
//! The float status, as the cloth's ([`gate_open`], [`FPSR_IN`]): the kernels run behind the float-mode gate (FPCR at
//! its default but FZ), FZ as the guest thread has it (the world and bone kernels take it, the curves' kernel runs under
//! it; the others' specs decline every call whose bits it could change). The lift raises none of FPSR's cumulative flags, so a kernel is told every
//! one of them is set already and reports none; FPSR is left as it was, and check mode compares it against the lifted
//! code's (both left as they were). Each kernel runs at the MXCSR its offline proof entered it at, whatever the game
//! thread's (FTZ and DAZ under FZ since #2235): the curves' and the world matrices' at the game's own word for the
//! call's FZ (`native_hook::fp::at_game_fz`: `0x1F80`, or `0x9FC0` under FZ; no write on a game thread, already there),
//! the others' at the default word (`native_hook::fp::at_default`).
//!
//! The log: an `animation` line at most every 10 s while calls come, and at the close with an `animation declines`
//! line a piece ([`stats`]); in check mode the first mismatch's detail.
#![allow(unsafe_code)]

mod bones;
mod curves;
mod ffi;
mod layout;
#[cfg(all(test, feature = "fake"))]
mod palette;
mod pass;
#[cfg(all(test, feature = "fake"))]
mod rotations;
mod stats;
mod whole;
#[cfg(all(test, feature = "fake"))]
mod world;

use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

use game_sites::{SiteCx, SiteFn};
use host_sys::ctx::Ctx;

/// How the animation runs (`HOS_NATIVE_ANIMATION`).
pub use native_hook::Mode;

/// The switch.
const SWITCH: &str = "HOS_NATIVE_ANIMATION";
/// The model pass's own switch.
const PASS_SWITCH: &str = "HOS_NATIVE_ANIMATION_PASS";

/// `HOS_NATIVE_ANIMATION` as read (bit 7: its start line not yet logged; 0xff: not read).
static MODE: AtomicU8 = AtomicU8::new(0xff);
/// `HOS_NATIVE_ANIMATION_PASS` as read, the same way.
static PASS_MODE: AtomicU8 = AtomicU8::new(0xff);
const UNLOGGED: u8 = 0x80;

/// Whether check mode's compare at the palette loops' way out has no site (the palette is unwired: no site of it is
/// placed, and its hook is run by the tests alone, which set this).
#[cfg(test)]
static END_MISSING: AtomicU8 = AtomicU8::new(0);

#[cfg(test)]
fn read_mode() -> Mode {
    native_hook::read_mode(SWITCH)
}

fn bits_of(cell: &AtomicU8, name: &str) -> u8 {
    let m = cell.load(Relaxed);
    if m != 0xff {
        return m;
    }
    let read = native_hook::read_mode(name) as u8 | UNLOGGED;
    match cell.compare_exchange(0xff, read, Relaxed, Relaxed) {
        Ok(_) => read,
        Err(now) => now,
    }
}

fn mode_bits() -> u8 {
    bits_of(&MODE, SWITCH)
}

fn mode_of(bits: u8) -> Mode {
    match bits & !UNLOGGED {
        0 => Mode::Off,
        1 => Mode::On,
        _ => Mode::Check,
    }
}

/// `HOS_NATIVE_ANIMATION`, read once.
#[must_use]
pub fn mode() -> Mode {
    mode_of(mode_bits())
}

/// `HOS_NATIVE_ANIMATION_PASS`, read once: the primary model pass, independent of the curves and the bone-matrix hook.
#[must_use]
pub fn pass_mode() -> Mode {
    mode_of(bits_of(&PASS_MODE, PASS_SWITCH))
}

/// Whether `cell`'s first call is this one (its start line not yet logged): the flag cleared.
fn first_call(cell: &AtomicU8, bits: u8) -> bool {
    bits & UNLOGGED != 0 && cell.compare_exchange(bits, bits & !UNLOGGED, Relaxed, Relaxed).is_ok()
}

/// The mode at a hook's call: the first call says it in the log (the start line; the callbacks are installed before
/// the log is open).
fn mode_at_call() -> Mode {
    let m = mode_bits();
    if first_call(&MODE, m) {
        let mode = mode_of(m);
        if mode != Mode::Off {
            host_sys::log::info(&format!(
                "animation: the curves and the bone matrices on the host ({SWITCH}{})",
                if mode == Mode::Check {
                    "=check: each call compared with the lifted code, which is kept"
                } else {
                    ", on by default; =0 runs it lifted"
                }
            ));
        }
    }
    mode_of(m)
}

/// Log the model pass's switch when its callback is installed.
fn log_pass_mode() {
    let m = bits_of(&PASS_MODE, PASS_SWITCH);
    if first_call(&PASS_MODE, m) && mode_of(m) != Mode::Off {
        host_sys::log::info(&format!(
            "animation: the primary part of a model's animation pass on the host ({PASS_SWITCH}{})",
            if mode_of(m) == Mode::Check {
                "=check: each call compared with the lifted code, which is kept"
            } else {
                ", on by default; =0 runs it lifted"
            }
        ));
    }
}

/// The animation's engine callbacks, by site: the leaf pieces' (the curves and the bone matrices) unless
/// `HOS_NATIVE_ANIMATION=0` (the plain hooks, or, while `HOS_NATIVE_ANIMATION_PASS=check`, hooks that stand aside
/// for the pass's reference), the model pass's unless `HOS_NATIVE_ANIMATION_PASS=0`, and none in a game build other
/// than the one whose addresses `layout.rs` names (the site rows may find these routines in another build; the hooks'
/// table cells, evaluators and entries are e0f3ccfa's). Called once at start (`game_core::engine::install`).
#[must_use]
pub fn callbacks() -> Vec<(&'static str, SiteFn)> {
    let (m, mut p) = (mode(), pass_mode());
    let mut v = Vec::new();
    if m == Mode::Off && p == Mode::Off {
        return v;
    }
    if p == Mode::Check
        && !host_sys::locations::resolved()
            .iter()
            .any(|(name, at)| name == "$site.animation.passEnd" && *at == layout::PASS_END)
    {
        host_sys::log::warn(
            "animation: HOS_NATIVE_ANIMATION_PASS=check needs a build made with LONGSHOT_CHECK_SITES=1 (its check \
             site animation.passEnd); using the translated pass",
        );
        p = Mode::Off;
    }
    if p == Mode::On && !layout::PASS_CODE.verify() {
        host_sys::log::info("animation: model pass code patched or unknown; using the translated pass");
        p = Mode::Off;
    }
    if host_sys::info::build_id() != layout::BUILD {
        host_sys::log::info(&format!(
            "animation: this game build is not the one the hooks' addresses are of ({}): no animation hook installed",
            &layout::BUILD[..8]
        ));
        return v;
    }
    if m != Mode::Off {
        // (the reference test only while the pass compares: the plain hooks do not read it)
        if p == Mode::Check {
            v.push(("animation.curves", on_curves_aside));
            v.push(("animation.bones", on_bones_aside));
        } else {
            v.extend_from_slice(ENGINE);
        }
    }
    if p != Mode::Off {
        log_pass_mode();
        if p == Mode::Check {
            v.push(("animation.pass", pass::on_pass_check));
            v.push(("animation.passEnd", pass::on_pass_end as SiteFn));
        } else if host_sys::paths::switch("HOS_AB")
            .is_some_and(|plan| plan.split_once('=').is_some_and(|(name, _)| name == PASS_SWITCH))
        {
            v.push(("animation.pass", pass::on_pass_ab));
        } else {
            v.push(("animation.pass", pass::on_pass));
        }
    }
    v
}

/// Engine registrations. The plain pass can use the lifted slot directly. Frame-cost runs keep the Rust trampoline
/// so its site counters still see the pass.
#[must_use]
pub fn engine_callbacks() -> Vec<(&'static str, game_sites::Handler)> {
    let frame_cost = host_sys::paths::switch("HOS_FRAME_COST").is_some_and(|v| !v.is_empty() && v != "0");
    callbacks()
        .into_iter()
        .map(|(name, f)| {
            let handler =
                if !frame_cost && name == "animation.pass" && core::ptr::fn_addr_eq(f, pass::on_pass as SiteFn) {
                    game_sites::Handler::C(pass::on_pass_direct)
                } else {
                    game_sites::Handler::Fn(f)
                };
            (name, handler)
        })
        .collect()
}

/// The pieces that beat the lift: the curves (on their kernel of 2026-12-09) and the bone matrices. Unwired, slower than
/// `main` @ `fe0f4577d`'s lift (#2235), their kernels and hooks kept and tested: the two blends, the world matrices (the
/// kernel alone, offline bench), the rotation rows and the palette's loops (the production hook).
const ENGINE: &[(&str, SiteFn)] = &[("animation.curves", curves::on_curves), ("animation.bones", bones::on_bones)];

/// Whether this call is inside the pass's translated primary part (check mode's reference).
fn in_pass_reference(cx: &mut SiteCx<'_, '_>) -> bool {
    // SAFETY: the context belongs to this callback for the duration of the read.
    pass::in_reference(unsafe { &*ctx(cx) })
}

/// `animation.curves` while the pass is in check mode: the plain hook, standing aside for its reference.
fn on_curves_aside(cx: &mut SiteCx<'_, '_>) -> i32 {
    if in_pass_reference(cx) {
        return 0;
    }
    curves::on_curves(cx)
}

/// `animation.bones` while the pass is in check mode: the plain hook, standing aside for its reference.
fn on_bones_aside(cx: &mut SiteCx<'_, '_>) -> i32 {
    if in_pass_reference(cx) {
        return 0;
    }
    bones::on_bones(cx)
}

/// At the close (the game's shutdown): the run's counts, and a line a piece with the reasons calls ran lifted.
pub fn end() {
    if mode() != Mode::Off || pass_mode() != Mode::Off {
        stats::end();
    }
}

/// `HOS_AB`'s side that runs the switch off (`HOS_AB=HOS_NATIVE_ANIMATION=0`): this call runs lifted. Asked once a
/// call, on the plain path only (check mode is not measured): each call is answered alone, nothing kept between two,
/// so a flip between any two calls is safe. One relaxed load when no A/B runs.
fn ab_off() -> bool {
    host_sys::paths::ab_value(c"HOS_NATIVE_ANIMATION", 1) == 0
}

/// `HOS_AB`'s side that runs the model pass's switch off (`HOS_AB=HOS_NATIVE_ANIMATION_PASS=0`): this pass runs
/// lifted (its leaf pieces then as `HOS_NATIVE_ANIMATION` says). Asked once a call, on the plain path only: each pass
/// is answered alone, nothing kept between two, so a flip between any two calls is safe.
fn pass_ab_off() -> bool {
    host_sys::paths::ab_value(c"HOS_NATIVE_ANIMATION_PASS", 1) == 0
}

/// The guest ranges the last model pass on this thread viewed, in order (the offline proof's look at the pages the
/// hook read).
#[cfg(feature = "fake")]
#[must_use]
pub fn pass_reads() -> Vec<(u64, u64)> {
    pass::last_reads()
}

/// The guest ranges the last model pass on this thread published (none when it declined), in order (the offline
/// proof's look at the bytes the hook wrote).
#[cfg(feature = "fake")]
#[must_use]
pub fn pass_writes() -> Vec<(u64, u64)> {
    pass::last_writes()
}

/// The models whose pass declined lately on this thread, forgotten (the offline proof's: each case runs the kernel).
#[cfg(feature = "fake")]
pub fn pass_forget_declined() {
    pass::forget_declined();
}

/// The last model pass on this thread's views and the runs its answer listed: (views, runs).
#[cfg(feature = "fake")]
#[must_use]
pub fn pass_requests() -> (usize, usize) {
    pass::last_requests()
}

/// The kernels' float-mode gate. The lift computes the game's floats by the host's model
/// (builder/crates/sem/src/fp.rs): FPCR.FZ and DN are read, NaNs are the Arm's, and none of FPSR's cumulative flags
/// (IOC, DZC, OFC, UFC, IXC, IDC) is raised. A kernel is written for FPCR at its default but FZ (round to nearest, no
/// DN, AHP, FZ16, trap enables or FEAT_AFP bits): that is the gate, whatever FPSR holds. The lifted code raises no
/// cumulative flag, so the host raises none either: each kernel is taken to start with every one of them set already
/// ([`FPSR_IN`], so it has none to add: the kernels' interfaces have no status result), and FPSR is left as it was.
pub(crate) fn gate_open(fpcr: u64) -> bool {
    fpcr & native_hook::regs::FPCR_NOT_PLAIN == 0
}

/// FPCR.FZ as the kernels take it (1 on, 0 off).
pub(crate) fn fz(fpcr: u64) -> core::ffi::c_int {
    ((fpcr >> 24) & 1) as core::ffi::c_int
}

/// The float status a kernel is told is set already: IOC, DZC, OFC, UFC, IXC, IDC. (The kernels' interfaces say so
/// themselves: they report no status, and the guest's is left as it was; the specs' "inexact already set" is this.)
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const FPSR_IN: u32 = native_hook::regs::FPSR_FLAGS;

/// The kernels' resolver of the ranges a routine reads: the host pointer of `[a, a + n)` by the host's range check
/// alone, or null.
/// The resolver refuses any range meeting the running routine's own stack frame ([`FRAME`]).
extern "C" fn range(a: u64, n: u64) -> *mut core::ffi::c_void {
    guest(a, n).map_or(core::ptr::null_mut(), <*mut u8>::cast)
}

thread_local! {
    /// The stack the running whole function (and what it calls) uses below the stack pointer at its entry, as
    /// `(start, bytes)`: the routine writes its frame there before it reads its inputs, so an input or an output in
    /// it is declined (none in a call with no frame: `(0, 0)`).
    static FRAME: core::cell::Cell<(u64, u64)> = const { core::cell::Cell::new((0, 0)) };
}

/// The routine's stack frame for the hook's call: below `sp`, `bytes` of it (0: none).
pub(crate) fn set_frame(sp: u64, bytes: u64) {
    FRAME.set((sp.wrapping_sub(bytes), bytes));
}

/// The host pointer of guest bytes `[a, a + n)` by the host's range check, or `None`; `None` too when they meet the
/// running whole function's own stack frame.
pub(crate) fn guest(a: u64, n: u64) -> Option<*mut u8> {
    if in_frame(a, n) { None } else { native_hook::mem::host(a, n) }
}

fn in_frame(a: u64, n: u64) -> bool {
    let (lo, len) = FRAME.get();
    len != 0 && native_hook::mem::overlaps(a, n, lo, len)
}

/// Hook-owned reads stage their bytes before any guest write. The C kernel ABI takes
/// resolved guest spans for its own loads.
fn read(a: u64, dst: &mut [u8]) -> bool {
    !in_frame(a, dst.len() as u64) && native_hook::mem::hook_read(a, dst)
}

/// The bone kernel's read resolver: [`range`], read-only.
extern "C" fn range_const(a: u64, n: u64) -> *const core::ffi::c_void {
    range(a, n).cast_const()
}

/// Whether any byte of `[a, a + n)` lies in the game's loaded image (every module the host reports: rtld, main, the
/// subsdks, the sdk; their code and data, which these routines never write), or in the main module.
fn in_image(a: u64, n: u64) -> bool {
    let (base, end) = host_sys::info::image_span();
    let main = host_sys::info::main_image();
    (end > base && native_hook::mem::overlaps(a, n, base, end - base))
        || (main.size != 0 && native_hook::mem::overlaps(a, n, main.base, main.size))
}

/// The resolver of the ranges a routine writes: as [`range`], and null when any byte lies in the game's loaded image.
/// The same on the plain path and in check mode.
extern "C" fn store(a: u64, n: u64) -> *mut core::ffi::c_void {
    if in_image(a, n) {
        return core::ptr::null_mut();
    }
    range(a, n)
}

/// The bone kernel's store check: 1 when [`store`] gives the range.
extern "C" fn store_ok(a: u64, n: u64) -> core::ffi::c_int {
    core::ffi::c_int::from(!store(a, n).is_null())
}

/// The context of the running hook.
fn ctx(cx: &mut SiteCx<'_, '_>) -> *mut Ctx {
    native_hook::regs::ctx(cx)
}

/// Serialises the tests that use the crate's shared state (the mode, the totals).
#[cfg(test)]
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A test's start: the stand-in host empty, the mode `m`, the totals at zero, nothing pending, the real kernels. Hold
/// the guard for the test.
#[cfg(test)]
pub(crate) fn test_start(m: Mode) -> std::sync::MutexGuard<'static, ()> {
    let g = TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    host_sys::fake::reset();
    host_sys::fake::set_build("test", layout::BUILD);
    host_sys::fake::set_locations(&[
        ("$site.animation.curves", layout::CURVES_FN),
        ("$site.animation.passEnd", layout::PASS_END),
        ("$site.animation.bones", layout::BONES_FN),
        ("$site.animation.pass", layout::PASS_SITE),
    ]);
    // (a build whose patches write nothing: every piece's code the game's own, asked again)
    host_sys::info::set_exefs_writes(Some(Vec::new()));
    for code in layout::CODE {
        code.forget();
    }
    MODE.store(m as u8, Relaxed);
    END_MISSING.store(0, Relaxed);
    PASS_MODE.store(Mode::Off as u8, Relaxed);
    stats::reset();
    palette::PENDING.set(None);
    rotations::KERNELS.set(rotations::Kernels::REAL);
    curves::KERNEL.set(curves::real_kernel);
    palette::KERNEL.set(palette::real_kernel);
    world::KERNEL.set(world::real_kernel);
    bones::KERNEL.set(bones::real_kernel);
    pass::KERNEL.set(pass::real_kernel);
    pass::forget_declined();
    g
}

/// A model pass test's start: as [`test_start`], the leaf pieces' switch off and the pass's `m`.
#[cfg(test)]
pub(crate) fn test_start_pass(m: Mode) -> std::sync::MutexGuard<'static, ()> {
    let g = test_start(Mode::Off);
    PASS_MODE.store(m as u8, Relaxed);
    g
}

#[cfg(test)]
mod pass_tests;
#[cfg(test)]
mod tests;
