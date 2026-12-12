# SDK maths sources

The unmodified sources and licences are in [Arm optimized-routines 23.01](../../../third_party/arm-optimized-routines/PROVENANCE.md) and [musl 1.2.5](../../../third_party/musl/PROVENANCE.md). We use Arm’s MIT option. The musl files retain their individual notices, including the Sun Microsystems grants. The builder ships both libraries’ notices under `data/licenses/`.

The files under `vendor/` are the local overrides and integration headers. The build takes every other translation unit from the corresponding upstream directory. These deliberate changes make the host compute the same results as the game’s maths routines. They were checked against both the Rust lift and the original routines.

The November work added native SDK maths to Longshot's former Python builder on `perf/native-libm` (PR #1904)
and its `perf/native-libm-more` follow-up. It built the public Arm and musl C sources with Clang at
`-O2 -march=x86-64-v3 -ffp-contract=on`. The November branch's game-free contraction test used the recorded
flags and checked the results on generated inputs, including inputs that distinguish contraction on from off.
The Rust-builder port carried the sources forward and made the contractions explicit so each fused operation still
rounds once with automatic contraction disabled. [November build and test record](https://git.magicbean.dev/MagicBeanDev/Longshot/commit/63ddb026f7aef49bb5a8314dbba51c2f995e0e81) · [Rust-builder import](https://git.magicbean.dev/MagicBeanDev/Longshot/commit/87c04f3997560c741c0b5abaa7882e9c2039f468)

The source review checked the override diffs against the pinned upstream C. It mapped each fused builtin to a
multiply-add or multiply-subtract within one original expression and checked that the compiled paths spell out each
such contraction. This includes the expressions that the local `acos.c` and `log10f.c` split into separate steps.
[PR #3320](https://git.magicbean.dev/MagicBeanDev/Longshot/pulls/3320)

- Arm `exp2f.c`, `expf.c`, `log2f.c`, `logf.c`, `powf.c`, and `sincosf.h` spell out those fused operations.
- musl `__rem_pio2_large.c`, `__rem_pio2f.c`, `__tandf.c`, `acos.c`, `acosf.c`, `asinf.c`, `atanf.c`, and `log10f.c` spell out those fused operations.
- Longshot's `musl/fmodf.c` implements the integer significand reduction used by musl with 64-bit remainder to reduce up to 40 bits at a time. Signed zero and the NaN that causes the entry to decline are produced from bits, so the operation needs no MXCSR changes. This local implementation uses Longshot's GPL-3.0-or-later licence.
- For tiny arguments `acosf.c` returns correctly rounded binary32 π/2, as musl’s FreeBSD source does by adding the two parts of π/2. FreeBSD likewise adds the low part for π at −1. The hook declines both endpoints, so their musl code is unmodified. [FreeBSD msun e_acosf.c](https://github.com/freebsd/freebsd-src/blob/releng/13.2/lib/msun/src/e_acosf.c)
- Arm uses its upstream AArch64 `TOINT_INTRINSICS` configuration. The local `math_config.h` implements round-half-away-from-zero inline over the documented integer range to remove runtime calls.
- `prefix_or.h` and `prefix_musl.h` give internal symbols private names. The musl prefix maps square roots, magnitude and floor to compiler builtins and selects musl’s unmodified `scalbn.c` for power-of-two scaling. The build disables math errno for these operations. Longshot's `musl/libm.h` is a shim that supplies the word operations, declarations and force-evaluation macros the retained sources need. It retains the musl MIT notice for the adapted macros.
