//! The animation kernels (`kernels/*.c`, C written from the specs in docs/dev/reference/native-animation/) compiled
//! into this crate, so they reach the game inside `liblongshot_rs.a` with the Rust that calls them.
//!
//! One file a kit ([`KERNELS`] for the game, [`OFFLINE`] for offline tests). Plain C (gnu11) that needs no runtime:
//! SSE and AVX intrinsics, MXCSR read and put back. No contraction of products into sums (the specs round each product apart from its sum unless they say
//! "fused"), no strict aliasing (the kernels read guest bytes through casts).
//!
//! Compiler and CPU level as `native-build` gives them to every native area (its crate docs): clang
//! ([`native_build::use_clang`]), at the game's CPU level, the target's baseline when cargo has no `-Ctarget-cpu`
//! ([`native_build::at_game_level`]). No kernel is built above that level: the rotations, curves and palette kernels
//! answer only where the build has SSE4.1 and FMA (each declines every call otherwise, as its spec says, so a baseline
//! build declines them all); the world and bone kernels answer at any level (their fused steps computed exactly
//! without the instruction); the pose sum answers without FMA only a pass that fills nothing and evaluates no curve,
//! and the pose scan, which has no float operation, at any level.

/// The wired kernels, the curves, bone matrices and pose evaluator.
const KERNELS: &[&str] = &["kernels/anim_curves.c", "kernels/anim_bones.c", "kernels/anim_pose.c"];
/// The unwired kernels and the C layout probe for the offline tests.
const OFFLINE: &[&str] =
    &["kernels/anim_rotations.c", "kernels/anim_palette.c", "kernels/anim_world.c", "kernels/layout.c"];

fn main() {
    let mut b = cc::Build::new();
    b.std("gnu11").flag("-ffp-contract=off").flag("-fno-strict-aliasing").opt_level(2).warnings(false);
    native_build::at_game_level(&mut b);
    native_build::use_clang(&mut b, "animation");
    b.files(KERNELS);
    if std::env::var_os("CARGO_FEATURE_FAKE").is_some() {
        b.files(OFFLINE);
    }
    println!("cargo:rerun-if-changed=kernels");
    b.compile("animation_kernels");
}
