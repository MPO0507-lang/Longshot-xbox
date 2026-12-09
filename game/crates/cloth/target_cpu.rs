// The CPU level the kernels are compiled for: read by build.rs (its `-march`) and by src/tests.rs.

/// The variable that names the kernels' level when the game's Rust names none (no `-Ctarget-cpu`): a release's game
/// Rust (scripts/longshot_builder.py game-rust: x86-64-v3) and a build from source's (longshot-builder from_source's
/// `cloth_cpu`: `RX_MARCH`'s level, else this PC's) are compiled at Rust's own baseline, and only the kernels take a
/// level. Cargo runs the build script again when it changes (`rerun-if-env-changed`), so the level is in the kernels'
/// fingerprint, never a fact of the PC that cargo cannot see.
pub const LEVEL_VAR: &str = "LONGSHOT_CLOTH_CPU";

/// The `-march` of the kernels, from what cargo gives the build script: `rustflags` (`CARGO_ENCODED_RUSTFLAGS`, its
/// flags apart at `\x1f`), `named` ([`LEVEL_VAR`]) and `features` (`CARGO_CFG_TARGET_FEATURE`, comma-separated).
/// Main's choice, for the tests: the Rust's `-Ctarget-cpu` (the last), else x86-64-v3 on every PC.
pub fn level(rustflags: &str, _named: Option<&str>, _features: &str) -> String {
    let mut words = rustflags.split('\x1f');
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
    cpu.unwrap_or_else(|| "x86-64-v3".to_string())
}
