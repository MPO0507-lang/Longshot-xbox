//! The spec-written distance walk and its direct-call adapter, compiled at the game's CPU level.

fn main() {
    let here = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("the manifest folder"));
    let hook = here.join("../native-hook/include");
    let rt = here.join("../../../builder/rt");
    for path in [here.join("kernels"), hook.clone(), rt.clone()] {
        println!("cargo:rerun-if-changed={}", path.display());
    }

    build().file("kernels/spatial_walk.c").compile("spatial_walk");
    for (name, fake) in [("spatial_native", false), ("spatial_native_fake", true)] {
        let mut b = build();
        b.file("kernels/spatial_native.c").include(&hook).include(&rt);
        if fake {
            b.define("NATIVE_HOOK_FAKE", None);
        }
        b.compile(name);
    }
}

fn build() -> cc::Build {
    let mut b = cc::Build::new();
    b.std("gnu11").flag("-ffp-contract=off").flag("-fno-strict-aliasing").flag("-fno-emulated-tls").opt_level(2);
    native_build::at_game_level(&mut b);
    native_build::use_clang(&mut b, "spatial");
    b
}
