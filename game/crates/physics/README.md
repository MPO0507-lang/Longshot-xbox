# physics

The convex vertex set's box, the EPA points' box and the EPA plane set-up run on host kernels with `HOS_NATIVE_PHYSICS` (on by default),
called by the lift directly: their rows are native ones (`native = "physics"`), so the lift writes each routine as a thin
wrapper that reads the area's byte and calls the piece's adapter, and runs the routine's own body on any call the adapter
declines ([native pieces](../../../docs/dev/reference/hooks.md#native-pieces)).
See [Native physics](../../../docs/dev/reference/native-physics/README.md) for the kernels' specs and proofs.

## Main parts

- `kernels/`: the kernels, C written from the specs, one file a kit (`physics_vbox.c`, `physics_worldbox.c`,
  `physics_bodybox.c`, `physics_contact.c`, `physics_epabox.c`, `physics_support.c`, `physics_relxf.c`,
  `physics_triangle.c`, `physics_epasetup.c`), each with its interface header (the call's arguments and results by
  meaning). `build.rs` compiles the wired kernels with `cc` (clang and the game's CPU level by `native-build`, gnu11,
  no contraction, no strict aliasing) into `liblongshot_rs.a`. The `fake` feature adds the unwired kernels, hooks and
  `kernels/layout.c` for the game-free tests. The layout fixture measures the interfaces for `src/ffi.rs`'s test.
- `kernels/physics_native.c`: the box adapters, `native_physics_vertexBox` and `native_physics_epaBox`, which
  the lift's wrappers call: the gate, the box outside the game's image, the initial bound, the kernel (the vertex box's
  at MXCSR's default word), the box's pages marked; C over `native-hook`'s `include/native_hook.h`. Built twice: for
  the game, and over the stand-in host for the tests (`fake_native_...`).
- `kernels/physics_native_epasetup.c`: `native_physics_epaSetup` uses the same C helpers. It checks the routine's
  96-byte frame, calls the kernel at the default MXCSR word, validates and publishes the solver state's stores in
  order, and marks the pages it wrote. The adapter leaves x0 holding the state's address.
- `src/lib.rs`: the switch into the area's byte `hos_native_physics` (`start()`, from `game_core::engine::install`;
  bound to `HOS_AB` on the plain path), the wired pieces' check entries (`native_check_physics_vertexBox`,
  `native_check_physics_epaBox`, `native_check_physics_epaSetup`), the float-mode gate, the guest-memory resolvers the hooks give the kernels (the
  routine's own frame refused; outputs outside the game's loaded image), and `end()` at the close. `WIRED` keeps the
  wired pieces' hooks behind a site's callback, their adapters' reference in the tests; `UNWIRED` the other hooks, for
  game-free tests.
- `src/whole.rs`: the hook of a whole function, which every piece is: the gate, the routine's frame (aligned, in the
  window, outside the image), the regions the routine may write refused in the game's image before any store, the
  kernel, the marks of what it wrote, x0 and FPSR's QC handed back, and check mode's compare, which a wired piece's
  check entry runs with the routine's own body the lift's wrapper gives it.
- `src/shadow.rs`: check mode's private copies: a checked call's kernel runs on copies of the memory it is given, so
  the lifted routine runs on memory the kernel never touched. `src/vbox.rs`, `worldbox.rs`, `bodybox.rs`, `contact.rs`, `epabox.rs`, `support.rs`,
  `relxf.rs`, `triangle.rs` and `epasetup.rs` are each piece's own: its arguments, the module's data it is given, the
  regions it may write. The contact hook and the EPA plane set-up adapter and check entry publish the stores their
  kernels return, in the routine's order.
- `src/stats.rs`: the counts (a call's published whole into its thread's table; a thread's table merged into the
  retired totals when it ends; one coherent snapshot for every line), the `physics` lines and the `physics declines`
  lines, over `native-hook`'s clock, lines and tables.
- `src/ffi.rs` (the kernels' interfaces), `src/layout.rs` (the supported build's addresses, and the argument registers
  and guest fields the hooks read).

## Reads

On a call it answers, a hook reads guest memory only on pages the game's routine also reads on that call (or in the
game image, which is always committed), so it cannot commit memory or fault where the routine would not. Where it
cannot know in advance that the routine reads a page on that call, it reads with a guarded copy (`copy_out`, which
fails instead of faulting and commits nothing) or declines. Writes match the routine's byte for byte. The reproof's
audit found:

- no ordinary load (`native_hook::mem::hook_read`, the lift's first touch) outside the routine's own loads;
- the kernels' ranges (`range`, `store`) all on the routine's pages;
- the body box's `copy_out` probes (`bodybox.rs`, `blocks`) read stream words the routine follows only on the path
  that appends to that stream, by design: a probe is guarded, so it cannot fault or commit a page, and a word it
  cannot copy declines the call.

## Hook costs

The production-hook measurements below predate the direct adapters. A plain callback applied the float-mode,
frame, output and kernel checks, then updated the returned registers, marked the pages it wrote and published its
counters. The Rust hooks apply the same memory rules in tests. An ordinary load uses `native_hook::mem::hook_read`
and follows the lift's first-touch and fault behavior. A speculative read uses `copy_out`. Check mode copies the
register file and the regions to compare.

The support point uses the speed pass of its fresh kernel. The isolated kernel bench measured 14.5 ns on
x86-64-v3 and 15.0 ns on plain x86-64, and the speed pass passed all 16 configurations in its exactness gate.

Before main's #2235, the production-hook harness timed ordinary answered calls with FPCR.FZ set. It used main's lift,
the branch's lift with its site disabled and the release callback through the branch's real trampoline. Values are in
ns per call, from three interleaved trials of 51 rounds (28 for body box). Total CPU load stayed below 10% in the
timed trials. Body box uses direct guest reads. Support and triangle use the readable-page bitmap. The other rows are
from the preceding hook-cost round.

| Piece | Main | Branch off | Branch on | Verdict |
|---|---:|---:|---:|---|
| bodyBox | 307.60 | 311.91 | 306.91 | off (timed with the stream reads that could fault; see below) |
| contact | 454.20 | 463.73 | 335.06 | declines every call in play (contact modifiers or point count), off |
| epaBox | 130.11 | 129.28 | 66.19 | wired |
| relXf | 65.92 | 64.49 | 53.91 | wired until main's #2235; slower since (the table below), left unwired |
| triangle | 36.10 | 34.26 | 92.62 | slower (92.62 against 36.10), left unwired; the kernel alone too since #2235 (below) |
| vertexBox | 158.09 | 157.97 | 71.12 | wired |
| worldBox | 76.29 | 78.53 | 53.69 | wired until main's #2235; slower since through the production hook (below), left unwired |
| support | 39.25 | 39.01 | 77.04 | slower (77.04 against 39.25), left unwired; the kernel alone too since #2235 (below) |
| epaSetup | | | | wired after #2235 and now called directly (below) |

Since `main`'s #2235 (`LONGSHOT_FP_NATIVE`: the lifted float code without its per-operation NaN checks, two to five
times faster), the baseline bench (main's own object of each routine against the branch's kernel alone, 2,000 kit
cases, 51 interleaved rounds; ns a call, medians, before the hook's own cost and the float-control guard) finds three
pieces slower than main's lift. Each is left unwired: its kernel, its hook and the tests that call them stay.

| Piece | Kernel | `main` @ `fe0f4577d` | Verdict |
|---|---:|---:|---|
| relXf | 35.02 | 25.27 | slower (35.02 against 25.27 ns a call, the kernel alone against `main` @ `fe0f4577d`'s lift, offline bench), left unwired |
| triangle | 41.07 | 20.72 | slower (41.07 against 20.72 ns a call, the kernel alone against `main` @ `fe0f4577d`'s lift, offline bench), left unwired |
| support | 20.07 | 19.74 | slower (20.07 against 19.74 ns a call, the kernel alone against `main` @ `fe0f4577d`'s lift, offline bench), left unwired |

The production-hook timing against `main` @ `fe0f4577d` (main's object, the release callback built from the branch's
head with the float-control guard, every arm at the game thread's MXCSR for the case's FZ; three interleaved trials of
28 rounds, the same sign in every trial; ns per answered call, medians) finds the world box slower too, hook and guard
counted. It is left unwired: its kernel, its hook (with its guard) and the tests that call them stay.

| Piece | Hook (on) | `main` @ `fe0f4577d` | Verdict |
|---|---:|---:|---|
| worldBox | 51.30 | 43.00 | slower (51.30 against 43.00 ns a call, the production hook against `main` @ `fe0f4577d`'s lift), left unwired |

Before the direct-call port, the EPA plane set-up took 295.46 ns a call through the production hook against
317.38 ns for main's lift. The hook's check run in the child Market (2026-12-07) compared 885,543 calls with
zero mismatches or declines.

The wired pieces have native rows in `game/sites/sites.toml` (and their lines in `builder/crates/sites/tests/
site_owners.txt`). An unwired piece has neither, so its lifted routine is lifted as without this.

### Called by the lift directly

The EPA plane set-up uses the same area byte and wrapper as the two boxes. The lift decides whether to wrap it by
checking the setup routine and its plane step. The adapter keeps the hook's frame and output checks, ordered
stores and page marks. Check mode compares the state's full span and x0, the callee-saved registers, and FPSR.

Since the wired pieces' rows became native ones, the lift's wrapper of each routine jumps to its adapter (the
[native pieces](../../../docs/dev/reference/hooks.md#native-pieces)). Timed on the r1207 production harness against
`main` @ `0ffba5481`'s lift (main's own object of the routine; the branch's lift of it, wrapper and body, with the byte
0 for off and 1 for on; today's hook the release callback of `native/physics` @ `cc6d7930b` behind its site, the same
cases), every arm at the game thread's MXCSR for the case's FPCR, at four code layouts (a pad of 0, 1104, 2208 and
3312 bytes linked first), five interleaved trials of 28 rounds of the 320 cases today's hook answered; ns per call,
medians, each layout's range:

| Piece | `main` | direct, off | direct, on | today's hook, on |
|---|---:|---:|---:|---:|
| vertexBox | 81.36 to 81.46 | 82.09 to 82.27 | 59.46 to 59.66 | 72.05 to 72.62 (95.81 at one layout) |
| epaBox | 67.89 to 68.07 | 68.26 to 68.42 | 48.44 to 48.49 | 61.96 to 62.33 (87.15 at one layout) |

The direct-call EPA plane set-up stayed wired on the production adapter. On 2026-12-10, with the
same pinned main lift, its medians across four code layouts were 320.36 ns main, 320.76 ns off and
238.97 ns on per pass. Each layout had five eligible interleaved trials on one logical CPU. The
area-byte test cost 0.41 ns per pass against main before rounding the separate medians.

Some links run a variant about 24 ns slower with the same code (today's hook at one layout each here, and the
direct path's first, framed wrapper at two of the vertex box's): DESIGN.md's layout penalty. What each step left on
the answered path costs, each taken out alone (timing only), at the layouts where neither ran slow:

| Step | vertexBox | epaBox |
|---|---:|---:|
| the wrapper's byte test | 0.2 to 0.4 | under the noise |
| the float-mode gate | about 0.3 | under the noise |
| the output's image test | 0.8 to 1.0 | 0.1 to 0.3 |
| the box's page marks | 0.6 to 0.8 | 0.6 to 0.7 |
| the window checks (the kernel's resolver and the initial bound's) | 1.4 to 1.5 | about 0.3 |
| MXCSR at the default word around the kernel (the vertex box alone) | 4.7 | (none: its kernel sets its own) |
| all of them together | 6.5 to 6.9 | 1.5 to 1.9 |

### Body box with direct reads

The first direct-read survey measured 300.85 against 306.34 ns. The confirmation narrowed the advantage to
0.69 ns. Those timings loaded the stream data (the first block, the holder, the entries, the writer, the second
block) with ordinary loads before the kernel runs, and the routine follows each stream only on the path that appends
to it. With the first block on a protected page, 42 of 320 fixtures completed in the lift and faulted in the hook.
Protecting the page reached through the second stream's holder gave 264 such cases.

The hook now probes those words with `copy_out` (`bodybox.rs`, `blocks`): a word it cannot copy declines the call,
and nothing faults or is committed where the lift would not touch. It reads the initial bound only for a convex
vertex set, whose box routine reads it. The probes have not been timed; the piece stays off with no site row.

### Contact in play

The kernel checks the point count first. It then declines when the world's 64-bit modifier mask and the pair's
64-bit flags share any bit. The kit requires this decline because the game may dispatch modifiers through a table.
The ordinary kit cases usually use a zero world mask, and the timing cohort included only answered fixtures.

| Child check-mode run | Calls | Answered | Modifier mask overlap | Point count outside 1–4 |
|---|---:|---:|---:|---:|
| Market | 912,109 | 0 | 909,641 | 2,468 |
| Kakariko | 240,731 | 0 | 230,724 | 10,007 |

An amended kit could cover modifier-enabled pairs by specifying the numerical work separately from modifier
dispatch. The lift would keep the original table walk and calls, with the same arguments, frame, visible writes
and ordering. The kit would define the live state at the boundary and any effects the continuation observes.
The proof would cover modifiers that read or change that state, as well as faults during dispatch.

## The compiler

`build.rs` builds the kernels by `native-build`'s rule (its crate docs): with clang whatever C compiler the rest of the
build is given (the one cargo is given when it is clang, else the clang the game's build takes; MSVC refused), at the
game's CPU level (the target's baseline when cargo has no `-Ctarget-cpu`). The kernels were written and proven with
clang. Five of them read the x86 float control (MXCSR) and put it back: the relative placement sets flush to zero for a
stretch (on a flush-to-zero call), the EPA plane set-up too (when its first pass under FZ met a subnormal; it reads
MXCSR's status flags to tell), the EPA box sets its own working control, the vertex box clears flush to zero where the
host had it set, and the body box changes nothing in between. Each of them keeps its float operations inside that
stretch: the EPA box with `#pragma STDC FENV_ACCESS ON`, the relative placement, the EPA plane set-up, the vertex box
and the body box by `build.rs` compiling them with `-ffp-model=strict` (its `FENV` list), which clang documents as that
pragma over the whole file; `-ffp-contract=off` still follows it. A kernel that writes MXCSR goes in that list or
carries the pragma. Each kernel is exact at x86-64 and at x86-64-v3 (its interface asks both), and none is built for a
level of its own, so none needs a CPU check.

## The float status

As the cloth's (`game/crates/cloth/src/lib.rs`, `gate_open` and `FPSR_IN`): the kernels run behind the float-mode gate
(FPCR at its default but FZ), FZ as the guest thread has it. The lift computes the game's floats with none of FPSR's
cumulative IEEE flags raised (`builder/crates/sem/src/fp.rs`), so a kernel is told every one of them is set already
(`FPSR_IN`) and reports none. The one flag the lift keeps is QC (saturation): the body box update's kernel reports it
when the routine's saturating narrowing saturates, and the hook ORs it into FPSR. Check mode compares FPSR against the
lifted code's.

The host's float control (MXCSR): since `main`'s #2235 a game thread's MXCSR has FTZ and DAZ set while the guest runs
with FZ (`0x9FC0`), where the offline proofs entered the kernels at the default word, `0x1F80`. The vertex box (it keeps
the caller's rounding), the world box (it leaves MXCSR alone; unwired, its hook keeps the guard), the EPA plane set-up
(it ORs FTZ and DAZ into the caller's word) and the relative placement (it ORs FTZ and DAZ into the caller's word;
unwired, its hook keeps the guard) are each called inside `native_hook::fp::at_default`: the kernel runs at `0x1F80`, the word its proof had,
and the caller's whole word is put back after, on the plain path and in check mode; check mode's lifted run stays
outside it. Without it the world box answered calls in its flush boundary class that its spec says it declines (a
product whose exact value lies just below the smallest normal flushes to zero under FTZ instead of rounding up to it,
and the kernel finds the class by the rounded product). The EPA box sets the whole word itself (`0x1F80`, `0x1FC0`
under FZ) before its first float operation and puts the caller's back, so it needs no guard.

Where flush to zero makes the Arm and the lift store different values (a product or a narrowing just below the
smallest normal single: the Arm flushes before rounding, the lift after), every kernel declines the call, and the
lifted code gives main's result.

A NaN the routine's own arithmetic makes (both operands NaNs, or none and the operation invalid: infinity times zero,
opposite infinities added) has x86's bits on main since #2235 (the lift's add, subtract, multiply, divide, FMA and
square root keep no NaN check), not the Arm's. A NaN that only comes through from an input is quieted the same on both.
So a kernel that would write a NaN it made declines the call (`nan`), and the lifted code gives main's bytes:

- the vertex box: any of its products or sums (the projections and the corners' double sums) that makes one; its
  exact path flags it as it computes into its own buffer and publishes the box only when none did (its fast path takes
  finite values only, so it cannot make one);
- the relative placement (unwired; its hook keeps the decline): a basis row holding a NaN, which with every
  participating input finite (the kernel declines any other) is one its products made, by overflowing to opposite
  infinities. The rows are tested in registers before the first store; the translation rows cannot make one.

## Code mods (ExeFS patches)

What a patch meets, file by file, when the build collects it (`build-driver`'s `clashes::refuse`, hooks.md "ExeFS
patch mods"), and at run time (native-hook's README, "Patched code runs translated"):

- A patch that writes any word a `physics.*` site is found or placed by (its signature words, its guard words, the
  entry of each of the routines), or that makes a signature match a second place, is refused whole: the build
  leaves that patch file out (the Mods tab says "cannot be applied"), whatever `HOS_NATIVE_PHYSICS` is.
- A patch that writes any other byte of a wired piece's code goes in, and that piece stands aside, decided when the
  lift runs: the lift writes the piece's wrapper only where no patch of the build (the image's `patch_ranges`) writes a
  byte of its routine or a routine it reaches by a direct call or a tail call (the EPA plane set-up's plane step
  `f_8173a830` among them), and lifts the routine as it would
  without the row otherwise (its log says `lift: native: physics.<piece>: ... runs translated`), in every mode. Nothing
  is asked during the run.
- The unwired support callback also checks its grouping policy (the module's data its kernel follows) against the
  build's ExeFS patch ranges (`host_sys::info::exefs_overlaps`). It declines when a patch may write the policy or the
  host cannot tell. The unwired pieces name no code: one is wired with its code named.

## Used by / uses

Used by `game-core` (`start()` at its install) and `longshot-game` (`end()` at `game_shutdown`); the lifted code calls
its adapters and check entries, and reads `hos_native_physics`. Uses `host-sys` (guest
memory, the log, the switches, running the lifted routine), `game-sites` (the sites) and `native-hook` (what a native
area's hooks share: the registers, checked guest memory, check mode's compares, the counts, the declines' lines).

## Tests

```
cargo test -p physics
```

On the stand-in host, game-free: the area's byte each switch value sets and `HOS_AB` flips, each wired piece's adapter
held to its hook on every kind of call (ordinary, under FZ, the gate shut, the output in the image, an input outside the
window, a NaN coming in and one made, a count declined; at the default MXCSR and a game thread's: the answer, the
bytes, the pages marked, x0, FPSR, the thread's word after), the adapters' copy of `layout.rs`'s values, the check
entries given the routine's body (no mismatch, and the planted faults caught), what each hook writes and hands back against its
kernel on the same bytes (guest memory at 64 GB and just below 2^39), each hook's decline of an input outside the window
with nothing written, an output in the game's image declined before any store, the float-mode gate, `HOS_AB`, flush to
zero, a game thread's float control (each wired piece's answer and bytes at MXCSR `0x9FC0` as at `0x1F80`, the caller's
word back, the unwired world box's flush boundary class declined by its hook), the EPA plane set-up's two planes,
retire step and closing walk, the pages it marks and its declines by reason, a NaN the vertex box's or the relative placement's arithmetic
makes declined with nothing written (a NaN the vertex box carries through, and an infinity the placement makes,
answered), the body box's QC and its frame, the frames' alignment and reach, the body box's unreadable block and its
lookup over its writes, the support point's patched policy, the marks of exactly what was written, check mode's
compare on every piece and the planted faults it must catch (a wrong byte, a write dropped, a lifted routine that
differs or that finds its memory touched, a wrong x0, a missing QC), a call it could not copy left uncompared, one
detailed line for two mismatches, a nested call's counts published with the outer one, the counts' lines, and the
interfaces' layout against the C compiler's. Exactness against the game's own routines is held offline in an Arm
emulator: it needs the game.
