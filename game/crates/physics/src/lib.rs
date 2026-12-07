//! `HOS_NATIVE_PHYSICS`: routines of the game's physics (Havok's narrow phase, solver and broadphase boxes) on host
//! code, bit for bit. On by default. `HOS_NATIVE_PHYSICS=0` runs the wired pieces ([`WIRED`]) lifted. [`UNWIRED`]
//! lists the other kernels, whose routines run lifted in every mode.
//!
//! Each kernel (`kernels/physics_*.c`) was written from a behavioural spec in docs/dev/reference/native-physics/.
//! A wired piece answers a whole function, called directly by the lift: its site row is a native one (`native =
//! "physics"`), so the lift writes the routine as a thin wrapper that reads the area's byte ([`hos_native_physics`]) and
//! calls the piece's adapter (`kernels/physics_native.c`, C over native-hook's `include/native_hook.h`) or its check
//! entry, and runs the routine's own body when the call is declined. The lift writes that wrapper only in the build the
//! row's entry names (`builds.e0f3ccfa`, whose addresses `layout.rs` holds) and only where the routine's code and every
//! routine its kernel absorbs is the game's own: an ExeFS patch of the build over any of it leaves the routine
//! translated alone (native-hook's README, "Patched code runs translated"). Nothing of that is asked during the run.
//!
//! | piece | routine | what | module |
//! |---|---|---|---|
//! | vertex box | `f_81746440` | a convex vertex set's box under a transform | [`vbox`] |
//! | world box | `f_81a040bc` (with `f_8170341c`) | an oriented box's world box, rounded outward | [`worldbox`] |
//! | body box | `f_817d9d80` | a body's box update at the solver's last substep, its stream records | [`bodybox`] |
//! | contact | `f_81779980` | a contact manifold's solver record and its cache rows | [`contact`] |
//! | EPA box | `f_8170a4e0` | the box of a set of points under a transform | [`epabox`] |
//! | support | `f_817472e0` | a small convex shape's support point along a direction | [`support`] |
//! | relative placement | `f_817036a0` | one transform expressed in another's frame | [`relxf`] |
//! | triangle | `f_80171a90` | a mesh face turned into a triangle shape | [`triangle`] |
//! | EPA plane set-up | `f_8173a5c0` (with `f_8173a830`) | the expanding polytope's new faces and their planes | [`epasetup`] |
//!
//! What a hook hands back: what a caller can see of the routine, and nothing else: the memory it writes, its return
//! value (the triangle set-up's shape address in x0; the EPA plane set-up keeps x0, the state's address; the others
//! return nothing) and the callee-saved registers, which the hook leaves as they were, as the routine does. Its
//! scratch registers and the flags are dead at its return: no caller reads one before writing it
//! (docs/dev/reference/native-physics/README.md says how that was found, routine by routine). The pieces leave
//! nothing below the stack pointer that later code reads: five have no frame; the EPA plane set-up's holds only the
//! registers it saves and restores; for the world box, the body box update and the contact set-up no reader of their
//! frames' bytes was found.
//!
//! Each piece is a hook site (docs/dev/reference/hooks.md): the `physics.*` rows of `game/sites/sites.toml`, the wired
//! ones native rows. The switch is read once at start ([`start`], from `game_core::engine::install`) into the area's
//! byte, which every wrapper reads:
//!
//! - `HOS_NATIVE_PHYSICS=0` (byte 0): every call runs lifted, as without this.
//! - unset or `1` (byte 1): a call on the host when its kernel can give the game's bits, else lifted. `HOS_AB` may flip
//!   the byte within a run (`HOS_AB=HOS_NATIVE_PHYSICS=0`: the host's A/B writes it at each change of side).
//! - `check` (byte 2): the kernel run on private copies of the memory ([`shadow`]), the lifted code run for real on
//!   memory the kernel never touched, and both compared at the routine's return (every byte of every destination the
//!   routine may write, found from its arguments; x0 where the routine sets it; the callee-saved registers; FPSR). The
//!   lifted result is the one kept. Slow: for a look in the game.
//!
//! The float status, as the cloth's ([`gate_open`], [`FPSR_IN`]): the kernels run behind the float-mode gate (FPCR at
//! its default but FZ), FZ as the guest thread has it. The lift raises none of FPSR's cumulative IEEE flags, so a
//! kernel is told every one of them is set already and reports none; FPSR is left as it was. The one flag the lift
//! keeps is QC (saturation), which the body box update can raise: its kernel reports it, and the hook ORs it in.
//!
//! The log: in check mode, a `physics` line at most every 10 s while calls come, and at the close with a
//! `physics declines` line a piece ([`stats`]), and the first mismatch's detail. The plain path counts nothing (the
//! adapters keep no counts: a check run's lines are the in-game proof).
#![allow(unsafe_code)]

#[cfg(all(test, feature = "fake"))]
mod bodybox;
#[cfg(all(test, feature = "fake"))]
mod contact;
mod epabox;
mod epasetup;
mod ffi;
mod layout;
#[cfg(all(test, feature = "fake"))]
mod relxf;
mod shadow;
mod stats;
#[cfg(all(test, feature = "fake"))]
mod support;
#[cfg(all(test, feature = "fake"))]
mod triangle;
mod vbox;
mod whole;
#[cfg(all(test, feature = "fake"))]
mod worldbox;

use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// The area's byte, which the lift's wrapper of every wired piece reads (`builder/crates/edits`, `Wrap::Native`): 0 off,
/// 1 on, 2 check. 0 until [`start`] sets it from the switch, before the game's first frame.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static hos_native_physics: AtomicU8 = AtomicU8::new(0);

use game_sites::{SiteCx, SiteFn};
use host_sys::ctx::Ctx;

/// How the physics pieces run (`HOS_NATIVE_PHYSICS`).
pub use native_hook::Mode;

/// The switch.
const SWITCH: &str = "HOS_NATIVE_PHYSICS";

/// `HOS_NATIVE_PHYSICS` as read (bit 7: its start line not yet logged; 0xff: not read).
static MODE: AtomicU8 = AtomicU8::new(0xff);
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

/// `HOS_NATIVE_PHYSICS`, read once.
#[must_use]
pub fn mode() -> Mode {
    mode_of(mode_bits())
}

/// The mode at a check call: the first call says it in the log (the start line; the switch is read before the log is
/// open).
fn mode_at_call() -> Mode {
    let m = mode_bits();
    if m & UNLOGGED != 0 && MODE.compare_exchange(m, m & !UNLOGGED, Relaxed, Relaxed).is_ok() {
        let mode = mode_of(m);
        if mode != Mode::Off {
            host_sys::log::info(&format!(
                "physics: {} physics routines on the host, called by the lift directly ({SWITCH}{})",
                WIRED.len(),
                if mode == Mode::Check {
                    "=check: each call compared with the lifted code, which is kept"
                } else {
                    ", on by default; =0 runs them lifted"
                }
            ));
        }
    }
    mode_of(m)
}

/// The switch into the area's byte, which the lift's wrappers read ([`hos_native_physics`]), and on the plain path the
/// byte bound to `HOS_AB` (the host's A/B writes it at each change of side). Called once at start, before the game's
/// first frame (`game_core::engine::install`).
pub fn start() {
    let m = mode();
    hos_native_physics.store(m as u8, Relaxed);
    if m == Mode::On {
        host_sys::paths::ab_bind(c"HOS_NATIVE_PHYSICS", &hos_native_physics);
    }
}

/// The wired pieces' check entries (`native_check_<piece>`), which the lift's wrapper of each routine jumps to with the
/// routine's own body while the byte says `check`: the kernel on copies, the body, the compare; the body alone where
/// the call cannot be compared. The body's result is the one kept.
///
/// # Safety
///
/// `c` is the calling guest thread's own context, as the lifted code hands it; `body` the routine's own body.
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub unsafe extern "C" fn native_check_physics_vertexBox(c: *mut Ctx, body: whole::Body) {
    whole::check_entry::<vbox::VBox>(c, body);
}

/// The EPA box's check entry ([`native_check_physics_vertexBox`]'s rule).
///
/// # Safety
///
/// As [`native_check_physics_vertexBox`].
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub unsafe extern "C" fn native_check_physics_epaBox(c: *mut Ctx, body: whole::Body) {
    whole::check_entry::<epabox::EpaBox>(c, body);
}

/// The EPA plane set-up's check entry.
///
/// # Safety
///
/// As [`native_check_physics_vertexBox`].
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub unsafe extern "C" fn native_check_physics_epaSetup(c: *mut Ctx, body: whole::Body) {
    whole::check_entry::<epasetup::EpaSetup>(c, body);
}

/// The EPA plane set-up's direct entry over the hook's answer.
///
/// # Safety
///
/// As [`native_check_physics_vertexBox`].
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub unsafe extern "C" fn native_physics_epaSetup(c: *mut Ctx, body: whole::Body) {
    // SAFETY: the wrapper handed us its context and the routine's own body.
    unsafe { whole::plain_entry::<epasetup::EpaSetup>(c, body) }
}

/// The wired pieces, by site: their adapters and check entries are what the game runs; their hooks behind a site's
/// callback are the adapters' reference in the tests.
pub(crate) const WIRED: &[(&str, SiteFn)] =
    &[
        ("physics.vertexBox", vbox::on_vbox),
        ("physics.epaBox", epabox::on_epabox),
        ("physics.epaSetup", epasetup::on_epasetup),
    ];

/// The pieces whose hooks are kept for tests. Their site rows are absent so the lift adds no flag check.
#[cfg(test)]
pub(crate) const UNWIRED: &[(&str, SiteFn, &str)] = &[
    ("physics.bodyBox", bodybox::on_bodybox, "off: timed with faulting stream reads, its non-faulting probes untimed"),
    ("physics.contact", contact::on_contact, "declines every call in play (contact modifiers or point count), off"),
    ("physics.relXf", relxf::on_relxf, "slower (35.02 against 25.27 ns a call, the kernel alone), left unwired"),
    ("physics.support", support::on_support, "slower (20.07 against 19.74 ns a call, the kernel alone), left unwired"),
    (
        "physics.triangle",
        triangle::on_triangle,
        "slower (41.07 against 20.72 ns a call, the kernel alone), left unwired",
    ),
    (
        "physics.worldBox",
        worldbox::on_worldbox,
        "slower (51.30 against 43.00 ns a call, the production hook), left unwired",
    ),
];

/// At the close (the game's shutdown): in check mode, the run's counts, and a line a piece with the reasons calls ran
/// lifted.
pub fn end() {
    match mode() {
        Mode::Check => stats::end(),
        Mode::On => host_sys::log::info(&format!(
            "physics: {} physics routines on the host, called by the lift directly ({SWITCH}, on by default; =0 runs \
             them lifted; the plain path counts nothing, =check counts and compares)",
            WIRED.len()
        )),
        Mode::Off => {}
    }
}

/// The kernels' float-mode gate. The lift computes the game's floats by the host's model
/// (builder/crates/sem/src/fp.rs): FPCR.FZ and DN are read, NaNs are the Arm's, and none of FPSR's cumulative IEEE
/// flags (IOC, DZC, OFC, UFC, IXC, IDC) is raised. A kernel is written for FPCR at its default but FZ (round to
/// nearest, no DN, AHP, FZ16, trap enables or FEAT_AFP bits): that is the gate, whatever FPSR holds. The lifted code
/// raises no cumulative IEEE flag, so the host raises none either: each kernel is told every one of them is set
/// already ([`FPSR_IN`], so it has none to add), and FPSR is left as it was but for QC (the body box update's).
pub(crate) fn gate_open(fpcr: u64) -> bool {
    fpcr & native_hook::regs::FPCR_NOT_PLAIN == 0
}

/// FPCR.FZ as the kernels take it (1 on, 0 off).
pub(crate) fn fz(fpcr: u64) -> u32 {
    ((fpcr >> 24) & 1) as u32
}

/// The float status a kernel is told is set already: IOC, DZC, OFC, UFC, IXC, IDC (the kits' `status_already_set`).
pub(crate) const FPSR_IN: u32 = native_hook::regs::FPSR_FLAGS;

thread_local! {
    /// The stack the running whole function and its callees use below the stack pointer at its entry, as
    /// `(start, bytes)`: the routine writes its frame there before it reads its inputs, so an input or an output in
    /// it is declined (none in a call with no frame: `(0, 0)`).
    static FRAME: core::cell::Cell<(u64, u64)> = const { core::cell::Cell::new((0, 0)) };
}

/// The routine's stack frame for the hook's call: below `sp`, `bytes` of it (0: none).
pub(crate) fn set_frame(sp: u64, bytes: u64) {
    FRAME.set((sp.wrapping_sub(bytes), bytes));
}

/// Whether a resolved range would meet the routine's frame.
#[inline]
fn in_frame(a: u64, n: u64) -> bool {
    let (lo, len) = FRAME.get();
    len != 0 && native_hook::mem::overlaps(a, n, lo, len)
}

/// The host pointer of a guest range, or in check mode, of its private copy.
#[inline]
pub(crate) fn guest<const CHECK: bool, const FRAMED: bool>(a: u64, n: u64) -> Option<*mut u8> {
    if FRAMED && in_frame(a, n) {
        return None;
    }
    if CHECK && shadow::active() {
        return shadow::resolve(a, n);
    }
    native_hook::mem::host(a, n)
}

/// The kernels' range resolver. Every range must fit in the guest window.
extern "C" fn range<const CHECK: bool, const FRAMED: bool>(a: u64, n: u64) -> *mut core::ffi::c_void {
    guest::<CHECK, FRAMED>(a, n).map_or(core::ptr::null_mut(), <*mut u8>::cast)
}

/// Whether any byte of `[a, a + n)` lies in the game's loaded image (every module the host reports: rtld, main, the
/// subsdks, the sdk; their code and data, which these routines never write), or in the main module
/// (`native_hook::mem::in_image`, as the adapters' `nh_in_image` asks it).
pub(crate) fn in_image(a: u64, n: u64) -> bool {
    native_hook::mem::in_image(a, n)
}

pub(crate) struct Image {
    base: u64,
    size: u64,
    main: host_sys::info::MainImage,
}

impl Image {
    /// The host publishes these ranges before game threads start.
    pub(crate) fn load() -> Self {
        let (base, end) = host_sys::info::image_span();
        Self { base, size: end.saturating_sub(base), main: host_sys::info::main_image() }
    }

    pub(crate) fn overlaps(&self, a: u64, n: u64) -> bool {
        (self.size != 0 && native_hook::mem::overlaps(a, n, self.base, self.size))
            || (self.main.size != 0 && native_hook::mem::overlaps(a, n, self.main.base, self.main.size))
    }
}

/// The resolver of the ranges a routine writes: as [`range`], and null when any byte lies in the game's loaded image.
/// The same on the plain path and in check mode.
#[cfg(test)]
extern "C" fn store<const CHECK: bool>(a: u64, n: u64) -> *mut core::ffi::c_void {
    if in_image(a, n) {
        return core::ptr::null_mut();
    }
    range::<CHECK, false>(a, n)
}

/// The context of the running hook.
fn ctx(cx: &mut SiteCx<'_, '_>) -> *mut Ctx {
    native_hook::regs::ctx(cx)
}

/// N guest bytes at `a` by `plain` (or, in a checked call, from its copies), preserving the frame and check-mode
/// rules of the resolver.
#[inline]
fn load<const CHECK: bool, const FRAMED: bool, const N: usize>(
    a: u64,
    plain: fn(u64, &mut [u8]) -> bool,
) -> Option<[u8; N]> {
    let mut b = [0u8; N];
    if FRAMED && in_frame(a, N as u64) {
        return None;
    }
    if CHECK && shadow::active() {
        let p = shadow::resolve(a, N as u64)?;
        // SAFETY: the host pointer of N bytes of the call's copies.
        unsafe { core::ptr::copy_nonoverlapping(p, b.as_mut_ptr(), N) };
        return Some(b);
    }
    plain(a, &mut b).then_some(b)
}

/// A guest value the routine itself reads on this call: an ordinary load (`hook_read`, the lift's first touch).
#[inline]
pub(crate) fn read<const CHECK: bool, const FRAMED: bool, const N: usize>(a: u64) -> Option<[u8; N]> {
    load::<CHECK, FRAMED, N>(a, native_hook::mem::hook_read)
}

#[inline]
#[cfg(test)]
pub(crate) fn read64<const CHECK: bool, const FRAMED: bool>(a: u64) -> Option<u64> {
    read::<CHECK, FRAMED, 8>(a).map(u64::from_le_bytes)
}

#[inline]
#[cfg(test)]
pub(crate) fn read32<const CHECK: bool, const FRAMED: bool>(a: u64) -> Option<u32> {
    read::<CHECK, FRAMED, 4>(a).map(u32::from_le_bytes)
}

/// The plain path of [`probe`]: `host_sys::mem::copy_out`, which never faults and commits no page, refused below
/// guest 0x100000 as `hook_read` refuses it.
#[cfg(test)]
fn copy_probe(a: u64, out: &mut [u8]) -> bool {
    a >= 0x10_0000 && host_sys::mem::copy_out(a, out)
}

/// A guest value the routine may not read on this call (a speculative read, ahead of the kernel): copied without ever
/// faulting. `None` where it cannot be copied; the call then declines and the lifted routine reads (or does not read)
/// those bytes itself.
#[inline]
#[cfg(test)]
pub(crate) fn probe<const CHECK: bool, const FRAMED: bool, const N: usize>(a: u64) -> Option<[u8; N]> {
    load::<CHECK, FRAMED, N>(a, copy_probe)
}

#[inline]
#[cfg(test)]
pub(crate) fn probe64<const CHECK: bool, const FRAMED: bool>(a: u64) -> Option<u64> {
    probe::<CHECK, FRAMED, 8>(a).map(u64::from_le_bytes)
}

#[inline]
#[cfg(test)]
pub(crate) fn probe32<const CHECK: bool, const FRAMED: bool>(a: u64) -> Option<u32> {
    probe::<CHECK, FRAMED, 4>(a).map(u32::from_le_bytes)
}

/// Serialises the tests that use the crate's shared state (the mode, the totals).
#[cfg(test)]
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A test's start: the stand-in host empty, the mode `m`, the totals at zero, the real kernels. Hold the guard for
/// the test.
#[cfg(test)]
pub(crate) fn test_start(m: Mode) -> std::sync::MutexGuard<'static, ()> {
    let g = TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    host_sys::fake::reset();
    MODE.store(m as u8, Relaxed);
    hos_native_physics.store(0, Relaxed);
    host_sys::info::set_exefs_writes(Some(Vec::new()));
    stats::reset();
    whole::FAULT.set(None);
    shadow::reset();
    g
}

#[cfg(test)]
mod tests;
