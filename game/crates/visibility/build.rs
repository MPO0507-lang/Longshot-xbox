//! Build the spec-written C kernels with the gates' flags, with clang at the game's CPU level (`native_build`):
//! the game's `-Ctarget-cpu`, else the target's baseline. The occlusion stretches' kernel (`kernels/vis_occloops.c`)
//! takes its SSE4.1, AVX2 and FMA paths only where the compiler's level has them. Build the unwired box test with
//! `fake` for offline checks.

fn main() {
    let mut build = cc::Build::new();
    native_build::use_clang(&mut build, "visibility");
    native_build::at_game_level(&mut build);
    build
        .std("gnu11")
        .flag("-ffp-contract=off")
        .flag("-fno-strict-aliasing")
        .opt_level(2)
        .warnings(true)
        .extra_warnings(true)
        .warnings_into_errors(true);
    if std::env::var_os("CARGO_FEATURE_FAKE").is_some() {
        build.file("kernels/visibility_kernels.c");
    }
    build.file("kernels/vis_occloops.c");
    println!("cargo:rerun-if-changed=kernels");
    build.compile("visibility_kernels");
}
