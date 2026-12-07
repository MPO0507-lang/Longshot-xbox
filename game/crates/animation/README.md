# animation

The skeletal animation hooks run by default under `HOS_NATIVE_ANIMATION`. Each wired kernel gives
the game's result bit for bit. A declined call runs lifted. The
[animation reference](../../../docs/dev/reference/native-animation/README.md) describes the nine kernels and their proofs. The `fake` feature adds the unwired kernels and hooks for offline tests.

## Wired and unwired

Since `main` @ `fe0f4577d` took #2235 (`LONGSHOT_FP_NATIVE`), its lifted float code is two to five times faster. The
offline bench (`main`'s own object of the routine against the kernel, 2,000 kit cases, 51 interleaved rounds, median
ns a call, before the hook's own cost and the float-control guard) finds four kernels slower than that lift. The
production-hook timing (`main`'s object against the release callback with the float-control guard, every arm at the
game thread's MXCSR for the case's FZ; three interleaved trials of 28 rounds, the same sign in every trial; median ns
per answered call) finds three more pieces slower, the rotation rows and the world matrices among them though their
kernels alone are faster. The curves, on a kernel of 2026-12-09 written from their kit revised for speed and widened to
a game thread's prior exception flags, then sped up from that kit, and the bone matrices are wired:

| Piece | Verdict |
|---|---|
| blend | slower (38.10 against 16.52 ns a call, the kernel alone against `main` @ `fe0f4577d`'s lift, offline bench), left unwired |
| blendQuat | slower (28.64 against 19.67 ns a call, the kernel alone against `main` @ `fe0f4577d`'s lift, offline bench), left unwired |
| rotRows | slower (51.20 against 41.92 ns a call, the production hook against `main` @ `fe0f4577d`'s lift), left unwired; the kernel alone: faster (29.91 against 44.78 ns a call, the same bench) |
| curves | faster (100.79 against 146.14 ns a call, the production hook against `main` @ `0ffba5481`'s lift), wired; the kernel alone: 74.41 against 195.50 ns a call (its kit's bench against the same lift); the first kernel was slower (275.30 against 267.24 ns a call, the kernel alone against `main` @ `fe0f4577d`'s lift, offline bench) |
| palette | slower (297.57 against 97.07 ns a call, the production hook against `main` @ `fe0f4577d`'s lift), left unwired |
| bones | faster (2,074.61 against 6,892.99 ns a call, the production hook against `main` @ `0ffba5481`'s lift), wired |
| world | slower (403.53 against 269.94 ns a call, the production hook against `main` @ `0ffba5481`'s lift), left unwired; the kernel alone: faster (345.43 against 479.94 ns a call, its kit's bench against the same lift) |

An unwired piece has no site and no callback: the game runs its translated code, as on `main`. Its kernel, its hook
and their tests stay (the tests run the hook directly).

The curves' and the world matrices' numbers (2026-12-09, on their new kernels) and the bones' (2026-12-08): the
branch's lift of the routine with the site (the world matrices' restored for the timing alone) and the release callback
against `main` @ `0ffba5481`'s own object of it, on ordinary inputs on which main, off and on agree on every observable
byte, each answered (270 for the curves, 320 for the world matrices and for the bones); every arm at the game thread's
MXCSR for the case's FZ (for the curves and the world matrices carrying prior exception flags as their kits' mix has
them, two of every three calls a flag other than inexact); one pinned core, interleaved arms, five trials of 28 rounds,
medians, the same sign in every trial; total CPU 14 to 35 % during the curves' and the world matrices' trials. Site off: 147.28 (curves), 263.51
(world) and 6,851.36 (bones). Through the same hook the curves' kernel it replaced gave 129.58 against 146.51, the
world matrices' 459.27 against 269.80 (three trials). The world kernel alone is faster than the lift on its kit's bench
(about 27 bones a call); through the hook, on these inputs, it is slower. The curves' kernel of 2026-12-08 gave 106.23
against 145.93 through the same hook with no prior flags, but declined two thirds of the game's calls (the reference,
"How the kernels were made"). A plain call's counts are published in one go (`stats::plain_done`): taking that
publication out moved the curves' hook by under 1 ns a call (2026-12-08: 106.23 to 105.78), so the counting costs no
more than the timing's noise.

## Production hook timings

Median ns per call on ordinary answered inputs, with 31 interleaved rounds of main, branch off and branch on.
The harness used the production lift, site trampolines and release callbacks. Total CPU averaged below 10%
both before and during each accepted measurement. These timings predate #2235: the verdicts that stand are the
table above's.

| Piece | Main | Off | On | Verdict then |
|---|---:|---:|---:|---|
| blend | 44.0 | 45.6 | 78.9 | slower (78.9 against 44.0), left unwired |
| blendQuat | 39.4 | 38.7 | 69.8 | slower (69.8 against 39.4), left unwired |
| rotRows | 56.9 | 57.0 | 45.3 | wired (unwired since #2235, above) |
| curves | 184.2 | 185.8 | 133.6 | wired (unwired after #2235; wired again on its new kernel, above) |
| palette | 300.3 | 298.2 | 285.3 | wired (unwired since #2235, above) |
| bones | 8,523.0 | 8,554.2 | 1,652.6 | wired |
| world | 565.4 | 570.0 | 469.3 | wired (unwired since #2235, above) |
| poseSumA (a pass) | 419.93 | 420.03 | 430.49 | slower (430.49 against 419.93 ns a pass), left unwired |
| poseSumB (a pass) | 457.52 | 466.40 | 445.21 | wired |
| poseSumC | | | | not timed, left unwired |
| poseSumD (a pass) | 399.03 | 396.41 | 447.09 | slower (447.09 against 399.03 ns a pass), left unwired |
| poseScanE (a pass) | 148.49 | 162.13 | 302.91 | slower (302.91 against 148.49 ns a pass), left unwired |
| poseScanF (a pass) | 169.07 | 203.60 | 302.82 | slower (302.82 against 169.07 ns a pass), left unwired |

The pose stretches of `f_801d99a0` (the four driver-list sums and the two descendant scans) were timed on 2026-12-07
with a cut of the routine's IR at each stretch, entered at its head and left at its way out, the same for main, off
and on (three interleaved trials, seven for sum a; the median of the trial medians; a quiet PC). Sum c's way out was
not mapped in main's IR in the time box, so it was not timed. Only sum b beats main's lift and is wired
(`animation.poseSumB`, its way out `animation.poseSumBEnd` in check mode). The other five are left unwired: no rows
in `game/sites/sites.toml` (an off site still costs the lift a flag check), nothing installed (`UNWIRED_POSE` in
`src/lib.rs`, `pose::WIRED`); their hooks and kernels stay, and the tests run them on the stand-in host. A later,
wider rewrite can call them directly or put their rows back.

TSC brackets on the original callbacks put counter publication at 89 ns for blend, 78 for blendQuat,
81 for rotRows, 86 for curves and 93 for palette. A plain call now publishes only its changed counters under
the same sequence number. Only check mode looks up the flag that prevents recursion into the lifted function.
Whole functions with no frame skip the frame bookkeeping. The palette site runs after its prologue, so its
resolver checks the guest window alone. Its staged store reuses the pointer that passed the output guard.

The blend, blendQuat and bones timings use the per-page readable bitmap. Each blend's read audit counted just
three `ReadProcessMemory` calls across its entire ordinary input set. Removing the old cache collisions brought
the two blends down from 718.1 and 702.7 ns. Both retain their kernel and hook tests.

The hooks read their scalar inputs and staged blend record with `native_hook::mem::hook_read`: a plain
bounds-checked copy, with no atomicity beyond the copy's, that commits a reserved Windows page as the game's own
load would. A hook uses it only on pages the routine reads in that call, for data no other thread writes during the
call. The C kernels take resolved guest ranges. The palette, curves, world and bones interfaces return staged
results.

**Reads.** On a call it answers, a hook reads guest memory only on pages the game's routine also reads on that call
(or in the game image, which is always committed). It may copy whole spans whose ends the routine reads, so it can
read some bytes the routine skips, but it never touches a page the routine would not, so it cannot commit memory or
fault where the routine would not. Writes match the routine's byte for byte. Where a hook cannot know in advance that
a page will be read, it uses a guarded read or declines the call.

The rotation rows read the result's kind byte first, then its quaternion or its three angles, into a copy the
kernel takes. They read the coefficient cells and tables only on the angles' way, the only way that reads them. Their
reads were audited against the routine in Unicorn (seeds 11 and 31, the data at 64 GB and just below 2^39, 20,000
cases each): every byte the hook reads is one the routine reads on that call.

Bones returns complete records (each one's old bytes with the routine's writes applied) without a write mask. Before
the kernel runs, the hook takes what the kernel reads and serves it through the kernel's read resolver. A nonempty
call checks the full input and output ranges against the guest window and stack frame. It then reads in spans, each
with one `hook_read`, every page of each span one the routine reads on that call:

- the header's records' address and count;
- the weights, from the first through the last (at an 80-byte stride every page of that span holds a weight the
  routine reads), with record 0's bytes before its weight when they are on the first weight's page; else those bytes
  in a read of their own, only when record 0 is computed;
- the output records from the header word of the first record not skipped through the last one's, split only where a
  whole page between two such header words holds none (the routine reads the header word of each record not
  skipped, and no other old output byte).

A call takes three reads on average (at most four in the audit below), where the fix round's took 37 (one for each
record not skipped). The spans hold bytes the routine skips (the bytes between the weights and between the header
words), on pages it reads (**Reads** above). An audit against the routine in Unicorn (seeds 11 and 31, the data at
64 GB and just below 2^39, FZ on and off, 20,000 cases each) found every page these reads touch to be one the routine
reads on that call. The kernel and the stores decide
from that one read of the weights. Skipped records and the 12 bytes the routine never writes are not stored. A record
the two-row way stops at its zero tests keeps its rows unwritten: the hook puts a nonzero word in row 0's lane 3,
which every computed record stores as `+0`. When the weights were first batched, across 320 ordinary inputs, the
audit counted one pose-pointer read and one weight-span read per call, down from one pointer and an average of 88.75
individual weights; batching reduced hook-on time from 2,397.3 ns to 1,652.6 ns. The bones and rotRows timings above
predate the reads taken before the kernel and the copy of the result.

## Main parts

- `kernels/`: the kernels, C written from the specs, one file a kit (`anim_rotations.c`: the two blends and the
  rotation rows; `anim_curves.c`; `anim_palette.c`; `anim_world.c`; `anim_bones.c`; `anim_pose.c`: the pose
  evaluator's driver-list sum and descendant scan, with the kit's `pose_libm.h`, musl's arc cosine and arc tangent
  under their own notice), each with its interface header
  (the calls' arguments and results by meaning). `build.rs` compiles them with `cc` (clang only, gnu11, no
  contraction, no strict aliasing, at the game's x86-64 level) into this crate, so they reach the game inside
  `liblongshot_rs.a`; `kernels/layout.c` measures the interfaces for `src/ffi.rs`'s test.
- `src/lib.rs`: the switch, `HOS_AB`, the float-mode gate, the guest-memory resolvers the kernels are given, and
  `callbacks()`, the engine callbacks `game_core::engine` installs at start (the curves' and the bone matrices'; none
  with `HOS_NATIVE_ANIMATION=0`); `end()` at the close.
- `src/whole.rs`: the shared implementation for whole-function hooks: the gate, the kernel's staged answer, its outputs
  accepted before any write, the stores in the routine's order, check mode's compare. `src/rotations.rs` (the blends,
  the rotation rows), `src/curves.rs`, `src/world.rs` and `src/bones.rs` are each piece's own: its arguments, its
  writes, the regions it may write.
- `src/palette.rs`: the palette's loops (a jump over them; unwired, no site) and check mode's compare at their way out.
- `src/pose.rs`: the pose evaluator's six stretches in `f_801d99a0` (four sums, two scans; sum b's the one jump site
  wired), what each hands back, and check mode's compares at their ways out; `src/pose_tests.rs` their tests.
- `src/stats.rs`: the counts (a call's published whole into its thread's table; a thread's table merged into the
  retired totals when it ends; one coherent snapshot for every line), the `animation` lines and the
  `animation declines` lines, over `native-hook`'s clock, lines and tables.
- `src/ffi.rs` (the kernels' interfaces), `src/layout.rs` (the supported build's addresses, and the argument
  registers and guest fields the hooks read).

## One piece out

To unwire a piece, remove its entry in `lib.rs`'s `ENGINE` and its rows in `game/sites/sites.toml`
and `builder/crates/sites/tests/site_owners.txt`. Removing the site also removes its flag check from the lift.
Kernel and hook tests can still call the implementation directly.

## The compiler

`build.rs` builds the kernels as `native-build` builds every native area's (its crate docs): with clang, the compiler
cargo is given when it is clang, else the clang the game's build needs (MSVC refused), and at the game's CPU level (its
`-Ctarget-cpu`), the target's baseline when cargo is run without one. The kernels were written and proven with clang,
and they keep each product apart from its sum by what clang honours (`-ffp-contract=off`). No kernel is built above
the game's level.

What each kernel needs to answer: the rotations, the curves and the palette SSE4.1 and FMA (their specs round each
fused step once); a build without them declines every one of their calls and the lifted code runs. The world and
bone kernels answer in any x86-64 build (their fused steps computed exactly without the instruction). The pose sum
needs FMA for a pass that evaluates a curve or fills a bone (without it the pass declines, `build`); the pose scan has
no float operation and answers in any build. A release's
x86-64-v3 has both. The tests check either: built at x86-64-v3 the answers, at the baseline (a plain `cargo test`) the
declines.

## The float status

As the cloth's (`game/crates/cloth/src/lib.rs`, `gate_open` and `FPSR_IN`): the kernels run behind the float-mode gate
(FPCR at its default but FZ), FZ as the guest thread has it (the world and bone kernels take it; the others' specs
decline every call whose bits it could change). The lift computes the game's floats with none of FPSR's cumulative
flags raised (`builder/crates/sem/src/fp.rs`), so a kernel is told every one of them is set already (`FPSR_IN`: the
kernels' interfaces assume it, and they report no status) and FPSR is left as it was. Check mode compares FPSR against
the lifted code's: both leave it as it was.

Each hook calls its kernel at the MXCSR its offline proof entered it at, the caller's whole word put back after. Since
`LONGSHOT_FP_NATIVE` (#2235) a game thread's MXCSR follows FPCR.FZ, `0x9FC0` (FTZ and DAZ) while the game runs with FZ.
The curves' and the world matrices' kernels were proven at that word (their kits' interfaces): they run inside
`native_hook::fp::at_game_fz`, MXCSR at `0x1F80`, or `0x9FC0` under the call's FZ (the caller's flags kept); on a game
thread, already at that word, it costs a read of MXCSR and no write. The flags a game thread's MXCSR holds are its
earlier work's: those two kernels answer under any of them as with none and leave them set. The other kernels were proven at the default word and only save and
restore MXCSR, so they run inside `native_hook::fp::at_default` (`0x1F80`, the caller's flags kept); without it they
would compute under a word their proofs never entered them at. The guard is one a hook call, around the whole kernel
(the bone and palette kernels' loops over records are inside it), in on and check mode alike; check mode's lifted run
stays outside it, at the thread's word. The unwired pieces' hooks keep it. A test runs the curves' and the bone
matrices' hooks, and the unwired rotation rows', palette's and world matrices', at `0x9FC0` and at `0x1F80` and finds
the same answer and bytes, each kernel entered at its proof's word, and the caller's word back; another runs the curves'
at FZ off and on from either word; two more run the curves' and the world matrices' from each of the 64 combinations of
the six flags at either FZ and find the answer and bytes of the clean word, the thread's flags kept (the curves' kernel
of 2026-12-08 failed it). The
curves' kernel answers only in a build with FMA (`-Ctarget-cpu=x86-64-v3` or above): at the baseline it declines every
call, and these tests check that.

## NaN results

Since `LONGSHOT_FP_NATIVE` (#2235) the lift's add, subtract, multiply, divide, fused multiply-add and square root give
x86's NaN bits where they make a NaN (the default NaN `0xFFC00000`, x86's choice between two NaN operands), not the
Arm's. The world kernel of 2026-12-09 may decline, with `nan`, a call in which an operation makes or carries a NaN into
a float the call stores, and gives every such NaN it answers with the game's exact bits (its kit's interface); it
computes every bone into its staged answer first and the hook stores nothing of a declined call. A NaN only copied (a
parent's matrix copied whole, the parent's last column in the compensated case) is stored as its bits. (The world
matrices are unwired.) The curves' kernel of 2026-12-09 likewise may decline a call whose curve values or cache floats
would hold a NaN, made or carried from an input (its kit's interface), and gives every NaN it answers with the game's
exact bits.

## Code mods

A piece's hook answers only where its code is the game's own (`native-hook`'s README, "Patched code runs translated"): no
ExeFS patch of the build writes a byte of its routine, or of the routines its kernel computes in place of calling them
(the curves' key searches and evaluators, the bone matrices' import stub for the SDK's `sqrtf`, the pose sum's property reads, handle tests, segment walk, angle fill and library stubs), or of the callers the
kits name (the world matrices' caller `f_81500960`, the bone matrices' thunk `f_802c8380`), as the build's
patch ranges say (the game module carries them). The palette's span is all of `f_81500200`, the code around its loops included, as the hook's
answer rests on what that code leaves and reads. Each span runs from the routine's entry to the next function's in the
lift's function table (`layout.rs`). The module's location table must also confirm the expected animation site and
show no placed mod hook in those spans. The check covers worker sites even before a subscriber enables them. A piece
caches both checks on its first call. A patch, an overlapping mod hook, or missing build metadata leaves calls lifted
and adds to the `animation declines` count for "code: patched or unknown code".

What a patch meets, file by file, when the build collects it (`build-driver`'s `clashes::refuse`, hooks.md "ExeFS
patch mods"):

- A patch that writes any word an `animation.*` site is found or placed by (its signature words, its guard words, the
  entry of its whole function: the curves' and the bone matrices', or the pose stretches' entry and way out), or that makes a signature match a second place,
  is refused whole: the build leaves that patch file out (the Mods tab says "cannot be applied"), whatever
  `HOS_NATIVE_ANIMATION` is.
- A patch that writes any other word of the wired routines, or of what their kernels absorb, goes in, and the pieces
  whose code it writes run lifted: the patched code runs, as with `HOS_NATIVE_ANIMATION=0`.

## Used by / uses

Used by `game-core` (its engine callbacks) and `longshot-game` (`end()` at `game_shutdown`). Uses `host-sys` (guest
memory, the log, the switches, running the lifted routine), `game-sites` (the sites) and `native-hook` (what a native
area's hooks share: the registers, checked guest memory, check mode's compares, the counts, the declines' lines).

## Tests

```
cargo test -p animation
```

On the stand-in host, game-free: which callbacks the switch installs, what each hook writes and hands back against its
kernel on the same bytes (guest memory at 64 GB and just below 2^39), the declines and their reasons, each wired
piece's hook run lifted when a patch writes the last byte of its code or the build gives no patch list, `HOS_AB`,
flush-to-zero, check mode's compare catching planted faults (a wrong byte, a write left out, a write added, a wrong
x10; at the pose loops' ways out a byte off, a run left out, the sum, a constant, a live register, FPCR), the counts'
lines, and the interfaces' layout against the C compiler's. Exactness against the game's own
routines is held offline in an Arm emulator: it needs the game.
