//! The effect area's kernels (`kernels/*.c`, C written from the specs in docs/dev/reference/native-fx/) compiled into
//! this crate, so they reach the game inside `liblongshot_rs.a` with the Rust that calls them.
//!
//! The emitter axes ship in `fxt_kernels.c`. The `fake` feature adds the angle fraction in the same file, the layout
//! probe and the reverb kernel (`reverb_kernel.c`).
//! Plain C (gnu11) that needs no runtime but the C library: SSE / AVX intrinsics where the build has them, the x86 float
//! environment set and restored around the float work. No contraction of products into sums (the specs say where an
//! operation is fused), no strict aliasing (the kernels read guest bytes through casts).
//!
//! Compiler and level by native-build's rule (its crate docs): always clang, the trigger kernels and the layout at the
//! game's level (the target's baseline when cargo has no `-Ctarget-cpu`). The one exception is the reverb's kernel,
//! which works with AVX2 and FMA only: it is built for x86-64-v3 under a name of its own and called only after the CPU
//! is checked for both (src/ffi.rs); on any other CPU every reverb call runs lifted.

fn main() {
    let fake = std::env::var_os("CARGO_FEATURE_FAKE").is_some();
    let x86 = std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64");
    // (the trigger kernels and the layout at the game's level: their plain forms are exact at every level)
    let mut b = base();
    native_build::at_game_level(&mut b);
    b.file("kernels/fxt_kernels.c");
    if fake {
        b.define("NATIVE_HOOK_FAKE", None).file("kernels/layout.c");
    }
    b.compile("fx_kernels");
    // (the reverb's kernel does its work with AVX2 and FMA only: built for x86-64-v3 whatever the game's level, under a
    // name of its own, and called only on a CPU that has both (src/ffi.rs, reverb_fast))
    if fake && x86 {
        let mut r = base();
        r.flag("-march=x86-64-v3").define("reverb_process", "fx_reverb_process_v3");
        r.file("kernels/reverb_kernel.c");
        r.compile("fx_reverb_v3");
    }
    println!("cargo:rerun-if-changed=kernels");
}

/// A build of the kernels' C: clang ([`native_build::use_clang`]), gnu11, no contraction of products into sums, no
/// strict aliasing, -O2.
fn base() -> cc::Build {
    let mut b = cc::Build::new();
    b.std("gnu11").flag("-ffp-contract=off").flag("-fno-strict-aliasing").opt_level(2).warnings(false);
    native_build::use_clang(&mut b, "fx");
    b
}
