//! The physics kernels (`kernels/physics_*.c`, C written from the specs in docs/dev/reference/native-physics/)
//! compiled into this crate, so they reach the game inside `liblongshot_rs.a` with the Rust that calls them.
//!
//! One file a kit ([`KERNELS`] for the game, [`OFFLINE`] for the remaining pieces). Plain C (gnu11) that needs no runtime: SSE and
//! AVX intrinsics, MXCSR read and put back. No contraction of products into sums (the specs round each product apart
//! from its sum), no strict aliasing (the kernels read guest bytes through casts).
//!
//! Clang, at the game's CPU level: `native_build`'s rule (its crate docs say it in full). `use_clang` builds them with
//! clang whatever compiler the rest of the build is given (five of the kernels read the x86 float control, MXCSR, and
//! put it back, four of them setting it for a stretch, and they were proven as clang builds them); `at_game_level`
//! builds them for the level the Rust of the game is built for, the target's baseline when cargo has none (a crate's
//! own tests). Each kernel is exact at x86-64 and at x86-64-v3 (its interface asks both), and none is built for a level
//! of its own: nothing above the target's baseline is reachable without a `-Ctarget-cpu` that allows it.
//!
//! The rule for MXCSR ([`FENV`]): a kernel that writes MXCSR (`_mm_setcsr`) is compiled with its float operations kept
//! inside the window it sets. The EPA box says so itself (`#pragma STDC FENV_ACCESS ON`); every other one is listed in
//! [`FENV`] and compiled with `-ffp-model=strict`, which clang documents as behaving as though that pragma opened the
//! file (it is `-frounding-math` with `-ffp-exception-behavior=strict`: no float operation moves across the MXCSR
//! intrinsics). The no-contraction rule stays (`-ffp-contract=off` after it). A new kernel that writes MXCSR goes in
//! [`FENV`] or carries the pragma.
//!
//! The wired pieces' adapters ([`ADAPTERS`]: what the lift's wrapper of each routine calls directly) are C over
//! native-hook's `include/native_hook.h` and the lift's guest model (`builder/rt/a64.h`), built twice: for the game, and
//! over the stand-in host for the crate's tests (`NATIVE_HOOK_FAKE`, its symbols `fake_native_...`, which nothing of the
//! game names, so the game's link never takes that object).

/// The game's kernels: the convex vertex box, the EPA points box and the EPA plane set-up.
const KERNELS: &[&str] = &["kernels/physics_vbox.c", "kernels/physics_epabox.c", "kernels/physics_epasetup.c"];
/// The kernels exercised by offline tests.
const OFFLINE: &[&str] = &[
    "kernels/physics_worldbox.c",
    "kernels/physics_bodybox.c",
    "kernels/physics_contact.c",
    "kernels/physics_support.c",
    "kernels/physics_relxf.c",
    "kernels/physics_triangle.c",
];

/// The wired pieces' adapters, called by the lift's wrappers.
const ADAPTERS: &[&str] = &["kernels/physics_native.c", "kernels/physics_native_epasetup.c"];

/// The kernels that write MXCSR without `#pragma STDC FENV_ACCESS ON`, compiled with
/// `-ffp-model=strict` (the crate's rule above): the convex vertex box, the body box update, the relative placement,
/// the EPA plane set-up.
const FENV: &[&str] =
    &["kernels/physics_vbox.c", "kernels/physics_bodybox.c", "kernels/physics_relxf.c", "kernels/physics_epasetup.c"];

fn main() {
    let fake = std::env::var_os("CARGO_FEATURE_FAKE").is_some();
    let offline = if fake { OFFLINE } else { &[] };
    let (fenv, plain): (Vec<&str>, Vec<&str>) = KERNELS.iter().chain(offline).copied().partition(|k| FENV.contains(k));
    let mut b = build(false);
    b.files(plain);
    if fake {
        b.file("kernels/layout.c");
    }
    println!("cargo:rerun-if-changed=kernels");
    b.compile("physics_kernels");
    build(true).files(fenv).compile("physics_kernels_fenv");
    let here = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo's manifest folder"));
    let hook = here.join("../native-hook/include");
    let rt = here.join("../../../builder/rt");
    for dir in [&hook, &rt] {
        println!("cargo:rerun-if-changed={}", dir.display());
    }
    for (name, fake) in [("physics_native", false), ("physics_native_fake", true)] {
        let mut a = build(false);
        a.files(ADAPTERS).include("kernels").include(&hook).include(&rt);
        if fake {
            a.define("NATIVE_HOOK_FAKE", None);
        }
        a.compile(name);
    }
}

/// The kernels' compile: gnu11, -O2, no contraction, no strict aliasing, the game's CPU level, clang
/// (`native_build`); `strict` adds `-ffp-model=strict` before the no-contraction flag (the [`FENV`] kernels).
fn build(strict: bool) -> cc::Build {
    let mut b = cc::Build::new();
    b.std("gnu11");
    if strict {
        b.flag("-ffp-model=strict");
    }
    b.flag("-ffp-contract=off").flag("-fno-strict-aliasing").opt_level(2).warnings(false);
    native_build::at_game_level(&mut b);
    native_build::use_clang(&mut b, "physics");
    b
}
