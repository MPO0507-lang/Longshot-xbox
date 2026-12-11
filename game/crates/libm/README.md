# SDK maths

The Rust builder resolves the wired SDK maths exports listed in `host/sdk_maths.c` by name. The lift tests the enable byte and calls each export's C entry in this crate with the guest context and the resolved entry. C checks eligibility and writes the ABI result. Returning zero runs the lifted routine. A second byte combines the CPU check done at startup with the choice to enter Rust for comparisons or counters.

`HOS_NATIVE_LIBM` defaults to on. Use `0` to leave the shared enable byte clear and run the lifted functions without a host call or `check` to compare each eligible native answer with the lifted result. The comparison runs on the original context, suppresses nested native maths on that guest context, and keeps the lifted result. The native candidate uses local outputs, so check mode never has to restore guest buffers. Check mode or `HOS_NATIVE_LIBM_LOG=1` enables per-export periodic and shutdown counters for answers, decline reasons, comparisons and mismatches. The first mismatch per export logs the input, FPCR and both results when it happens. Each thread adds its counts to the totals every 256 calls, and the final line adds only the shutting-down thread's, so it leaves out each other thread's last calls (fewer than 256). Check mode takes one process-wide lock twice per compared call to note the guest contexts being compared, which changes thread timing a little in that mode.

The builder emits each selected entry hook when it lifts the SDK. The switch is read later at startup. The wired entries still load the enable byte and branch with `HOS_NATIVE_LIBM=0`. The paired kit measured 0.014 to 0.029 ns per call for the disabled branch over the empty loop with clean host FP flags. Unwired SDK functions run their lifted bodies without an enable-byte check. `fmodf` and `round` operate on the argument bits and leave MXCSR untouched.

The direct entries for `exp2f`, `cosf`, `log10f` and `asinf` pass their gates, then tail-call a result writer compiled in the same translation unit as the vendored kernel. The writer returns to the lift after storing V0.

The C entries require x86-64-v3 and accept FPCR zero or FZ alone. A game thread's MXCSR follows FPCR.FZ (`a64_fpn_mxcsr`), which is the word the kernels need, so an entry runs its kernel as the thread is. It writes no MXCSR control bit there and leaves raised the exception flags the kernel raises, as lifted float code does. Nothing reads the host's flags: FPSR is guest state (`sem::sys`). The entry doesn't read MXCSR either. On a Ryzen 9 5900X, `stmxcsr` and the load of its slot took about 19 cycles, more than most of these kernels. One packed add of constants shows the three controls a result depends on: the rounding mode, FTZ and DAZ. Under any other controls the entry reads MXCSR, runs the call again at the word the kernel needs and puts the caller's word back with the probe's flags added. The probe raises the precision flag and, by mode, the denormal or the underflow flag. A thread with one of those three exceptions unmasked would trap in it, as it would in lifted float code. The Rust lift leaves cumulative FPSR flags unchanged, so each entry preserves the incoming FPSR. The entries decline NaNs, FZ subnormal inputs, and FZ results smaller in magnitude than twice the smallest normal (including zero and the entire bottom normal binade). This covers the tiny-before-rounding boundary where the Arm and lift can disagree. Each one-argument float export decides all of this on its argument bits before the kernel runs. Both FZ modes run the same path, with no taken branch before the kernel: FPCR enters the gates and the probe's compare as data. Over all 2³² arguments in both modes, the kernels' NaN and tiny results fall on exactly the arguments the entry tests. `powf` and `atan2f` test their results. They also decline the cheap shortcuts for powers with exponent ±1, logs of 1, inverse cosine at ±1 and `atan2f` with a zero first argument.

**Patched code.** The wired routines and their internal callees live in the SDK module (`sdk`). The build accepts ExeFS patches only for main's build id and checks that each write falls inside main (`game_files::patches`). It also ignores a mod's replacement `sdk` (`game_files::modules`). This confines the build's patch ranges to main, so the SDK hooks require no patch check. The builder places entry hooks on the SDK's own exports (`edits::entry_hooks::MODULE`). When a mod redirects a call in main, that call bypasses the original SDK export and any native hook on it.

## Entry selection

The paired kit measured the kernel through the direct C entry against main's lift at `0ffba5481`. The table gives main / ours in nanoseconds per answered call on ordinary finite inputs with clean host FP flags. The numbers are medians of five runs on one pinned core, each with 51 rounds and 128 repeats. A run's arms share an offset of up to 0.4 ns that changes from run to run, so compare main and ours within a table, not across tables.

| SDK export | FZ off | FZ on | Entry decision |
|---|---:|---:|---|
| `powf` | 26.48 / 7.80 | 26.48 / 7.80 | wired |
| `expf` | 24.47 / 3.49 | 24.45 / 3.49 | wired |
| `exp2f` | 6.99 / 3.01 | 6.96 / 3.01 | wired |
| `sinf` | 22.47 / 3.87 | 22.47 / 3.87 | wired with stack residue |
| `cosf` | 11.81 / 3.88 | 11.81 / 3.88 | wired |
| `sincosf` | 17.16 / 9.34 | 17.14 / 9.35 | wired with stack residue |
| `acos` | 12.16 / 4.87 | 12.16 / 4.87 | wired |
| `acosf` | 4.99 / 3.47 | 4.99 / 3.47 | wired |
| `atan2f` | 31.81 / 12.87 | 31.81 / 12.88 | wired with stack residue |
| `logf` | 16.95 / 3.48 | 16.95 / 3.48 | wired |
| `log2f` | 25.94 / 3.01 | 25.94 / 3.01 | wired |
| `log10f` | 24.76 / 5.72 | 24.76 / 5.72 | wired |
| `atanf` | 20.54 / 3.88 | 20.54 / 3.88 | wired |
| `tanf` | 6.42 / 3.49 | 6.41 / 3.49 | wired |
| `asinf` | 16.96 / 2.87 | 16.97 / 2.90 | wired |
| `fmodf` | 20.54 / 5.17 | 17.74 / 5.17 | wired |
| `round` | 7.29 / 2.23 | 7.29 / 2.17 | wired |

Before #2235, an in-game A/B at a 60 fps cap measured 0.53 % less process CPU time with the six hooks wired at the time (`powf`, `expf`, `acos`, `log2f`, `log10f`, `tanf`). The test ran three times per side, with A/A noise of about ±1 %. The December 6, 2026 in-game check found zero mismatches after a few minutes each in child Market and child Kakariko with every native switch at `check`. The earlier timed path wrote MXCSR twice per answer. No Intel CPU has been measured yet.

Correcting the caller's frame placement cleared the earlier data-path reads for `tanf`, `sincosf`, `sinf` and `asinf`. The corrected probe found no reader for `tanf`, `acos`, `expf`, `powf` or `asinf`. Three exports preserve callee-save bytes on the sampled read paths. `sinf` stores the incoming D8, FP and LR. `sincosf` stores the incoming D9, whose low byte reached a stack-string read. `atan2f` stores the upper half of the incoming LR, which a later routine can load from padding in an eight-byte slot. The entries derive the spills from the guest ABI registers, and check mode compares those bytes after the lift. The probes replay the continuations with only those spills present and compare the later writes, control flow and return state.

The probe surveyed 150 cases for each export where it found residue. For `tanf`, 38 of those cases left stack bytes. `exp2f`, `logf`, `log2f` and `log10f` left no stack bytes in 100 to 120 cases each. The follow-up compared 100 cases with unknown memory zeroed and 300 random-walk runs, sampling at most 40 caller sites. Each continuation stopped within three returns above the routine's caller or one million instructions, whichever came first. A rare reader outside the sampled paths or beyond that horizon could go undetected.

The fresh surveys found residue on 18 of 150 `acosf` inputs and all 150 `atanf` and `cosf` inputs. Each export had zero readers in 150 data continuations and 600 random walks. Both flip patterns changed one `atanf` walk, but the unflipped repeats also differed and the probe found no reader on that path. `fmodf` and `round` left no stack bytes in 150 cases each.

The spill check used 150 data continuations and 300 random walks per export and FZ mode, with the same horizon. It found zero reproducible differences. The controls varied on six `atan2f` continuations per FZ mode and on one `sincosf` walk with FZ on. The paired lift check also compared the selected bytes with seeded callee saves throughout its numerical test cases in both modes.

**Reads.** The hooks read FPCR and take their first argument from S0 or, for `acos` and `round`, D0. `powf`, `atan2f` and `fmodf` take their second argument from S1. The three entries with stack residue check the frame bounds before writing. `sincosf` also checks both output addresses and declines if either output touches the frame. Its kernel writes both four-byte results through the pointer arguments. Check mode reads them back there. The entry reads the lift's GPU page bitmap and marks each distinct watched output page once. See the guest-memory read rule in the [`native-hook` README](../native-hook/README.md).

The scalar hooks write S0 or D0 and zero the rest of V0. Scratch registers keep their earlier values. The entry selection relies on the stack probes' sampled paths.

The sources and licences are listed in [the provenance file](PROVENANCE.md). Run the game-free hook tests with `python -I scripts/dev.py cargo -- test -p longshot-libm`.
