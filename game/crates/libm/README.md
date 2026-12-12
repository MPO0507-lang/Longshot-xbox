# SDK maths

The Rust builder resolves the wired SDK maths exports listed in `host/sdk_maths.c` by name. The lift tests the enable byte and calls each export's C entry in this crate with the guest context and the resolved entry. C checks eligibility and writes the ABI result. Returning zero runs the lifted routine. A second byte combines the CPU check done at startup with the choice to enter Rust for comparisons or counters.

`HOS_NATIVE_LIBM` defaults to on. Use `0` to leave every enable byte clear and run the lifted functions without a host call or `check` to compare each eligible native answer with the lifted result. The comparison runs on the original context, suppresses nested native maths on that guest context, and keeps the lifted result. The native candidate uses local outputs, so check mode never has to restore guest buffers. Check mode or `HOS_NATIVE_LIBM_LOG=1` enables per-export periodic and shutdown counters for answers, decline reasons, comparisons and mismatches. The first mismatch per export logs the input, FPCR and both results when it happens. Each thread adds its counts to the totals every 256 calls, and the final line adds only the shutting-down thread's, so it leaves out each other thread's last calls (fewer than 256). Check mode takes one process-wide lock twice per compared call to note the guest contexts being compared, which changes thread timing a little in that mode.

The builder emits each selected entry hook when it lifts the SDK. Each entry loads its own enable byte and branches. `HOS_NATIVE_LIBM_MASK` sets those bytes from a decimal mask in the export order in `maths.h`, with `powf` at bit 0 and `round` at bit 16. The mask defaults to 131071. The original eight exports use 20039 and the next nine use 111032. The A/B timer publishes the selected mask when the side changes, so changing sides adds no work to an SDK call. `HOS_NATIVE_LIBM=0` overrides both values of the mask. `fmodf` and `round` operate on the argument bits and leave MXCSR untouched.

The direct entries for `exp2f`, `cosf`, `log10f` and `asinf` pass their gates, then tail-call a result writer compiled in the same translation unit as the vendored kernel. The writer returns to the lift after storing V0.

`sinf`, `sincosf`, `tanf` and `atanf` return the input bits directly for eligible arguments with magnitude below 2⁻¹². In that range `sincosf` writes 1 for cosine. These integer paths skip the host float-control probe and preserve the same guest stack spills and output write marks as the kernel paths.

The C entries require x86-64-v3 and accept FPCR zero or FZ alone. A game thread's MXCSR follows FPCR.FZ (`a64_fpn_mxcsr`), which is the word the kernels need, so an entry runs its kernel as the thread is. It writes no MXCSR control bit there and leaves raised the exception flags the kernel raises, as lifted float code does. Nothing reads the host's flags: FPSR is guest state (`sem::sys`). The entry doesn't read MXCSR either. On a Ryzen 9 5900X, `stmxcsr` and the load of its slot took about 19 cycles, more than most of these kernels. One packed add of constants shows the three controls a result depends on: the rounding mode, FTZ and DAZ. Under any other controls the entry reads MXCSR, runs the call again at the word the kernel needs and puts the caller's word back with the probe's flags added. The probe raises the precision flag and, by mode, the denormal or the underflow flag. A thread with one of those three exceptions unmasked would trap in it, as it would in lifted float code. The Rust lift leaves cumulative FPSR flags unchanged, so each entry preserves the incoming FPSR. The entries decline NaNs and FZ subnormal inputs. Tiny results, including signed zero and the smallest normal binade, use the same FTZ and DAZ semantics as main's default host-instruction lift (`LONGSHOT_FP_NATIVE`). The pair kernels still check results for NaNs. The entries also decline the cheap lifted shortcuts for powers with exponent ±1, logs of 1, inverse cosine at ±1 and `atan2f` with a zero first argument.

**Patched code.** The wired routines and their internal callees live in the SDK module (`sdk`). The build accepts ExeFS patches only for main's build id and checks that each write falls inside main (`game_files::patches`). It also ignores a mod's replacement `sdk` (`game_files::modules`). This confines the build's patch ranges to main, so the SDK hooks require no patch check. The builder places entry hooks on the SDK's own exports (`edits::entry_hooks::MODULE`). When a mod redirects a call in main, that call bypasses the original SDK export and any native hook on it.

## Entry selection

The paired kit measured the kernels through the direct C entries against main's lift at `0ffba5481`. The table gives main / ours in nanoseconds per answered call on ordinary finite inputs with clean host FP flags. The numbers are medians of five runs pinned to core 6 of a Ryzen 9 5900X, each with 51 rounds and 128 repeats. Compare main and ours within each row. The disabled branch measured under 0.1 ns per call over the empty loop in the ordinary runs.

| SDK export | FZ off | FZ on | Entry decision |
|---|---:|---:|---|
| `powf` | 31.20 / 13.04 | 30.21 / 12.91 | wired |
| `expf` | 31.14 / 5.83 | 30.91 / 5.88 | wired |
| `exp2f` | 13.45 / 4.87 | 13.44 / 5.08 | wired |
| `sinf` | 23.41 / 9.40 | 23.21 / 9.39 | wired with stack residue |
| `cosf` | 21.23 / 7.62 | 21.24 / 7.59 | wired |
| `sincosf` | 28.40 / 14.94 | 28.16 / 14.95 | wired with stack residue |
| `acos` | 17.66 / 8.81 | 17.54 / 8.79 | wired |
| `acosf` | 8.83 / 6.22 | 8.80 / 6.23 | wired |
| `atan2f` | 33.28 / 22.33 | 33.07 / 22.09 | wired with stack residue |
| `logf` | 17.35 / 5.42 | 17.26 / 5.46 | wired |
| `log2f` | 28.18 / 5.73 | 28.06 / 5.63 | wired |
| `log10f` | 25.10 / 8.40 | 25.02 / 8.40 | wired |
| `atanf` | 20.76 / 8.55 | 20.78 / 8.44 | wired |
| `tanf` | 11.12 / 5.99 | 11.06 / 6.07 | wired |
| `asinf` | 19.81 / 5.68 | 19.64 / 5.80 | wired |
| `fmodf` | 33.61 / 8.78 | 33.45 / 9.14 | wired |
| `round` | 6.27 / 3.75 | 6.15 / 3.77 | wired |

Inlining the write-watch widened `sincosf`'s advantage against the lift by 2.84 ns with FZ off and 3.29 ns with FZ on in the paired comparison. The retained tail calls had their largest effect on `log10f`, whose advantage widened by 1.05 and 1.22 ns in the final comparison. A direct `stmxcsr` control read cost 0.77 to 2.00 ns more across six unary exports and both modes. A `ptest` comparison gave mixed results, so the entries use the packed compare and movemask.

Before #2235, an in-game A/B at a 60 fps cap measured 0.53 % less process CPU time with the six hooks wired at the time (`powf`, `expf`, `acos`, `log2f`, `log10f`, `tanf`). The test ran three times per side, with A/A noise of about ±1 %. The December 6, 2026 in-game check found zero mismatches after a few minutes each in child Market and child Kakariko with every native switch at `check`. The earlier timed path wrote MXCSR twice per answer. No Intel CPU has been measured yet.

Correcting the caller's frame placement cleared the earlier data-path reads for `tanf`, `sincosf`, `sinf` and `asinf`. The corrected probe found no reader for `tanf`, `acos`, `expf`, `powf` or `asinf`. Three hooks reproduce bytes left below the caller's stack pointer (`SP`). Offsets below are inclusive and values are written in little-endian byte order.

| Export | Bytes relative to `SP` | Value at the call |
|---|---|---|
| `sinf` | −40 through −33 | Low 64 bits of the caller's `V8` |
| `sinf` | −32 through −25 | Caller's frame pointer (`X29`) |
| `sinf` | −24 through −17 | Return address (`X30` at entry) |
| `sincosf` | −64 through −57 | Low 64 bits of the caller's `V9` |
| `atan2f` | −20 through −17 | Upper 32 bits of the return address |

Two `sinf` random walks flagged possible later reads after stubbed calls. One reached an indexed read from a stack
array. A `sincosf` walk reached a stack-string read of the first byte in its range after stubbed calls. A follow-up
hand check for `atan2f` confirmed that a later routine can load the four bytes from padding in an eight-byte stack
slot and return them in the upper half of a register. The probe then replayed the continuations with just the listed
bytes restored and compared subsequent writes, control flow and return state. Check mode also compares the listed
bytes after running the lift. [Probe record in `69ce4d255`](https://git.magicbean.dev/MagicBeanDev/Longshot/commit/69ce4d2559c4acac5e3bdbdc61e9d40c461fbc00)

The SDK hooks retain these ranges because the probes found later readers or paths that can reach them. Exact
replacement on those paths requires the same bytes to be available to later readers alongside the same numerical
result. The cloth rule omits stack residue that a later unrelated function could read as an uninitialised local.
[Cloth's write rules](../../../docs/dev/reference/native-cloth/README.md#what-a-hook-hands-back)

The probe surveyed 150 cases for each export where it found residue. For `tanf`, 38 of those cases left stack bytes. `exp2f`, `logf`, `log2f` and `log10f` left no stack bytes in 100 to 120 cases each. The follow-up compared 100 cases with unknown memory zeroed and 300 random-walk runs, sampling at most 40 caller sites. Each continuation stopped within three returns above the routine's caller or one million instructions, whichever came first. A rare reader outside the sampled paths or beyond that horizon could go undetected.

The fresh surveys found residue on 18 of 150 `acosf` inputs and all 150 `atanf` and `cosf` inputs. Each export had zero readers in 150 data continuations and 600 random walks. Both flip patterns changed one `atanf` walk, but the unflipped repeats also differed and the probe found no reader on that path. `fmodf` and `round` left no stack bytes in 150 cases each.

The spill check used 150 data continuations and 300 random walks per export and FZ mode, with the same horizon. It found zero reproducible differences. The controls varied on six `atan2f` continuations per FZ mode and on one `sincosf` walk with FZ on. The paired lift check also compared the selected bytes with seeded callee saves throughout its numerical test cases in both modes.

**Reads.** The hooks read FPCR and take their first argument from S0 or, for `acos` and `round`, D0. `powf`, `atan2f` and `fmodf` take their second argument from S1. The three entries with stack residue check the frame bounds before writing. `sincosf` also checks both output addresses and declines if either output touches the frame. Its kernel writes both four-byte results through the pointer arguments. Check mode reads them back there. The entry reads the lift's GPU page bitmap and marks each distinct watched output page once. See the guest-memory read rule in the [`native-hook` README](../native-hook/README.md).

The scalar hooks write S0 or D0 and zero the rest of V0. Scratch registers keep their earlier values. The entry selection relies on the stack probes' sampled paths.

The sources and licences are listed in [the provenance file](PROVENANCE.md). Run the game-free hook tests with `python -I scripts/dev.py cargo -- test -p longshot-libm`.
