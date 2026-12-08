//! What the native areas' build scripts share (`game/crates/<area>/build.rs`): the C compiler their kernels are built
//! with and the CPU level they are built for. A build-dependency of each area crate; nothing of it reaches the game.
//!
//! **The compiler.** The kernels are proven exact as clang builds them: they change the x86 float environment
//! (flush-to-zero, the exception flags they read back) around their float work with intrinsics, and the order clang
//! keeps there is part of the proof. So they are built with clang whatever compiler the rest of the build uses
//! ([`use_clang`]): in the builder's build of the game, the clang it found for the game ([`BUILDER_CLANG`], which
//! build-compile's `cc_env` gives cargo from its `Toolchain::find`); in a cargo run of its own, the one cargo is given
//! for the target when it is clang, else the clang the game's build would take, looked for where
//! builder/crates/build-compile/src/toolchain.rs looks: `LONGSHOT_MINGW`'s for a Windows game, `LONGSHOT_LLVM`'s `bin`,
//! the emsdk's `upstream/bin` (`EMSDK`, else its default folder, `C:\emsdk` or `~/emsdk`), the PATH's. Only the kernels
//! take it: the rest of the build keeps the compiler it was given, GCC included.
//!
//! **The CPU level.** The level the Rust of the game is built for ([`target_cpu`]: `x86-64-v3` for a release, this
//! CPU's for a build from source), so the kernels run on every CPU the rest of the game does; the target's baseline
//! when cargo is run without one (a crate's own `cargo test`), so its tests run on any x86-64 PC. A kernel that needs
//! more than the baseline is built for that level under a name of its own and called only after the CPU is checked.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The variable the builder's build of the game gives cargo with the clang it found for the game (build-compile's
/// `rust::cc_env`, from its `Toolchain::find`; in its Rust store's key with the rest): the kernels' compiler before any
/// other ([`use_clang`]).
pub const BUILDER_CLANG: &str = "LONGSHOT_KERNEL_CLANG";

/// The CPU level the Rust of the game is built for (its `-Ctarget-cpu`, which build-compile takes from the C's
/// `-march`: `x86-64-v3` for a release, `native` for a build from source, `RX_MARCH`'s level); none when cargo is run
/// without one, and then the kernels are built for the target's baseline.
pub fn target_cpu() -> Option<String> {
    println!("cargo:rerun-if-env-changed=CARGO_ENCODED_RUSTFLAGS");
    cpu_of(&std::env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default())
}

fn cpu_of(flags: &str) -> Option<String> {
    let mut words = flags.split('\x1f');
    let mut cpu = None;
    while let Some(w) = words.next() {
        if let Some(v) = w.strip_prefix("-Ctarget-cpu=") {
            cpu = Some(v.to_string());
        } else if w == "-C"
            && let Some(v) = words.next().and_then(|n| n.strip_prefix("target-cpu="))
        {
            cpu = Some(v.to_string());
        }
    }
    cpu
}

/// `-march=` the game's level ([`target_cpu`]) on an x86-64 build that was given one; nothing otherwise (the target's
/// baseline).
pub fn at_game_level(b: &mut cc::Build) {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64")
        && let Some(cpu) = target_cpu()
    {
        b.flag(format!("-march={cpu}"));
    }
}

/// `b` built with clang: the builder's ([`BUILDER_CLANG`]) when it gives one, else the compiler cargo is given for
/// the target when it is clang, else the clang the game's build would take (the crate's docs). Stops the build, naming
/// `area` and where clang was looked for, only where the game's build would stop too (no clang at all: build-compile's
/// `compiler_missing`; the builder's clang not there), or for MSVC ([`refuse_msvc`]).
pub fn use_clang(b: &mut cc::Build, area: &str) {
    refuse_msvc(area);
    println!("cargo:rerun-if-env-changed={BUILDER_CLANG}");
    let builder = std::env::var_os(BUILDER_CLANG);
    let given_clang = || b.try_get_compiler().is_ok_and(|t| t.is_like_clang());
    let looked = clang_places();
    match choose(builder, given_clang, &looked, || on_path("clang")) {
        Clang::Builder(clang) => {
            if !clang.is_file() {
                panic!(
                    "{area}'s kernels are to be built with the builder's clang, {} ({BUILDER_CLANG}), and it is not \
                     there",
                    clang.display()
                );
            }
            b.compiler(clang);
        }
        Clang::Given => {}
        Clang::Found(clang) => {
            println!(
                "cargo:warning={area}: the kernels are built with {} (the C compiler given for the rest is not clang)",
                clang.display()
            );
            b.compiler(clang);
        }
        Clang::None => panic!(
            "{area}'s kernels need clang, and none was found (looked in {} and the PATH): Longshot's build needs it \
             too (docs/dev/setup.md); `python -I scripts/dev.py cargo -- ...` gives cargo tools.lock's",
            looked.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// Which clang [`use_clang`] takes.
#[derive(Debug, PartialEq, Eq)]
enum Clang {
    /// The builder's ([`BUILDER_CLANG`]).
    Builder(PathBuf),
    /// The compiler cargo is given: clang.
    Given,
    /// One looked for: the first of the places that is there, else the PATH's.
    Found(PathBuf),
    /// None anywhere.
    None,
}

/// [`use_clang`]'s choice, in its order: the builder's clang when the variable names one (empty: none), the given
/// compiler when it is clang, the first of `places` that is a file, the PATH's (`on_path`).
fn choose(
    builder: Option<OsString>,
    given_clang: impl FnOnce() -> bool,
    places: &[PathBuf],
    on_path: impl FnOnce() -> Option<PathBuf>,
) -> Clang {
    if let Some(clang) = builder.filter(|v| !v.is_empty()) {
        return Clang::Builder(PathBuf::from(clang));
    }
    if given_clang() {
        return Clang::Given;
    }
    match places.iter().find(|p| p.is_file()).cloned().or_else(on_path) {
        Some(clang) => Clang::Found(clang),
        None => Clang::None,
    }
}

/// The clangs the game's build would take before the PATH's, in its order (build-compile's toolchain.rs `find`, its
/// emsdk's default folder included: options.rs `Settings::from_lookup`).
fn clang_places() -> Vec<PathBuf> {
    let windows_game = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    for var in ["LONGSHOT_MINGW", "LONGSHOT_LLVM", "EMSDK", "HOME"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    places(windows_game, cfg!(windows), |var| std::env::var_os(var))
}

/// [`clang_places`] with the variables `get` gives: the game built for Windows (`windows_game`), the build run on
/// Windows (`windows_host`: where the emsdk's default folder is, and the name of the program).
fn places(windows_game: bool, windows_host: bool, get: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let exe = if windows_host { "clang.exe" } else { "clang" };
    let set = |var: &str| get(var).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut dirs = Vec::new();
    if windows_game && let Some(mingw) = set("LONGSHOT_MINGW") {
        dirs.push(mingw.join("bin"));
    }
    if let Some(llvm) = set("LONGSHOT_LLVM") {
        dirs.push(llvm.join("bin"));
    }
    let emsdk = set("EMSDK").unwrap_or_else(|| {
        if windows_host {
            PathBuf::from(r"C:\emsdk")
        } else {
            Path::new(&get("HOME").unwrap_or_default()).join("emsdk")
        }
    });
    dirs.push(emsdk.join("upstream").join("bin"));
    dirs.into_iter().map(|d| d.join(exe)).collect()
}

fn on_path(tool: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) { &[".exe", ""] } else { &[""] };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|d| exts.iter().map(move |e| d.join(format!("{tool}{e}"))))
        .find(|p| p.is_file())
}

/// No build for MSVC: the builder and the game are built for `x86_64-pc-windows-gnullvm` with llvm-mingw, on Windows
/// too.
pub fn refuse_msvc(area: &str) {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        panic!(
            "{area}'s kernels need clang, not MSVC's compiler: Longshot is built for x86_64-pc-windows-gnullvm with \
             tools.lock's llvm-mingw, which `python -I scripts/dev.py cargo -- ...` gives cargo (docs/dev/setup.md, \
             \"Windows\")"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{Clang, choose, cpu_of, places};
    use std::ffi::OsString;
    use std::path::PathBuf;

    #[test]
    fn the_builder_s_clang_comes_before_any_other() {
        let dir = std::env::temp_dir().join(format!("native-build-clang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let found = dir.join("clang");
        std::fs::write(&found, b"").unwrap();
        let places = [dir.join("none"), found.clone()];
        let path = || Some(PathBuf::from("/path/clang"));
        let builder = Some(OsString::from("/builder/clang"));
        assert_eq!(choose(builder.clone(), || true, &places, path), Clang::Builder("/builder/clang".into()));
        assert_eq!(choose(builder, || false, &[], || None), Clang::Builder("/builder/clang".into()));
        // (no builder: cargo's clang, else the first place that is there, else the PATH's)
        assert_eq!(choose(None, || true, &places, path), Clang::Given);
        assert_eq!(choose(Some(OsString::new()), || true, &places, path), Clang::Given, "empty: none");
        assert_eq!(choose(None, || false, &places, path), Clang::Found(found));
        assert_eq!(choose(None, || false, &places[..1], path), Clang::Found("/path/clang".into()));
        assert_eq!(choose(None, || false, &places[..1], || None), Clang::None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The places toolchain.rs's `find` looks before the PATH, the emsdk's default folder among them when `EMSDK` is
    /// unset (a Linux source build with clang in `~/emsdk/upstream/bin` and GCC on the PATH).
    #[test]
    fn the_places_are_the_builder_s_with_the_default_emsdk() {
        let vars = |set: &'static [(&'static str, &'static str)]| {
            move |v: &str| set.iter().find(|(k, _)| *k == v).map(|(_, x)| OsString::from(x))
        };
        assert_eq!(
            places(false, false, vars(&[("HOME", "/home/a")])),
            [PathBuf::from("/home/a/emsdk/upstream/bin/clang")]
        );
        assert_eq!(
            places(
                false,
                false,
                vars(&[("HOME", "/home/a"), ("LONGSHOT_LLVM", "/llvm"), ("LONGSHOT_MINGW", "/mingw")])
            ),
            [PathBuf::from("/llvm/bin/clang"), PathBuf::from("/home/a/emsdk/upstream/bin/clang")],
            "llvm-mingw only for a Windows game"
        );
        assert_eq!(
            places(true, false, vars(&[("LONGSHOT_MINGW", "/mingw"), ("EMSDK", "/e"), ("LONGSHOT_LLVM", "")])),
            [PathBuf::from("/mingw/bin/clang"), PathBuf::from("/e/upstream/bin/clang")]
        );
        assert_eq!(
            places(true, true, vars(&[])),
            [PathBuf::from(r"C:\emsdk").join("upstream").join("bin").join("clang.exe")]
        );
    }

    #[test]
    fn the_level_is_the_last_target_cpu_given_in_either_spelling() {
        assert_eq!(cpu_of(""), None);
        assert_eq!(cpu_of("-Copt-level=3"), None);
        assert_eq!(cpu_of("-Ctarget-cpu=x86-64-v3"), Some("x86-64-v3".into()));
        assert_eq!(cpu_of("-C\x1ftarget-cpu=native"), Some("native".into()));
        assert_eq!(cpu_of("-Ctarget-cpu=x86-64\x1f-C\x1ftarget-cpu=znver3"), Some("znver3".into()));
    }
}
