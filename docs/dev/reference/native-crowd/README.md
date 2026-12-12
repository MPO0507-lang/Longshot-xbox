# Native crowd: three collision avoidance routines

The `BRIEF*` and `*-as-given*` files stay as given to record what each kernel writer received, and each kit's `SPEC.md` and `INTERFACE.md` are the current reference.

The game's Havok AI collision avoidance (the townspeople steering round obstacles and each other) has three of its
routines on host kernels: two whole functions and one loop inside a larger routine, all three behind
`HOS_NATIVE_CROWD`. The kernels were written from a behavioural spec, and each hook hands back only what is read after it. This page says
how the kernels were made, how they are hooked, what was proven, and how to test a change. The kernels are
`game/crates/crowd/kernels/crowd_capsule.c` (the capsule routine), `crowd_agent.c` (the neighbour routine) and
`crowd_kernels.c` (the choice loop), C compiled into the game's Rust by the crate's `build.rs`; the hooks are
the Rust of `game/crates/crowd/src/` (`lib.rs`'s top comment is the short version).

## The pieces

| Piece | Game routine | Site | What the hook hands back |
|---|---|---|---|
| Capsule obstacles' time to impact | f_820e2520, whole | `crowd.capsule` (entry, can return): faster (107.14 against 152.79 ns a call through the production hook against `main` @ `0ffba5481`'s lift) | the score table and the accumulator it writes, x0 |
| A neighbour's time to collision and penalty | f_820e1d60, whole | `crowd.agent` (entry, can return): faster (203.57 against 239.45 ns a call through the production hook against `main` @ `0ffba5481`'s lift) | the penalty table, the score table and the accumulator it writes, x0 |
| The best candidate's choice | the scoring loop of f_820e3140 | `crowd.choose` (a jump to the loop's way out) | the best score of each lane and its group's index (v21, v28) |

All three are routines of the collision avoidance's worker thread. What stays translated: the rest of f_820e3140 around its loop (the call before it, the pick of the best lane after it), the loop
while the Havok monitor records (its calls and stores), and any call a kernel declines.

## What a hook hands back

The rule, from the review of #2036: memory, the return value and the callee-saved registers are what a caller can see.
A hook writes those and what the rest of its own routine reads, and no other register and no flags.

- **The two whole functions** store what the routine stores, in its order (the accumulator, the penalty table, the score table), and set x0. Everything else the routine leaves (its
  scratch registers, the flags) is dead at its return: the capsule routine's one caller (f_820e2350) masks w0 and
  returns to f_820def60, which writes them before it reads them; the neighbour routine's one caller (f_820def60) does
  the same right after the call. The kernel computes none of it. A region the kernel would write must be accepted by the
  hook's `store` resolver (in the guest window, no byte in the game's loaded image: any of its modules), or the call is
  declined before anything is written. Check mode compares x0 first, then every destination the routine may write, found
  from its arguments whatever the call's path (the score table through its cell, the neighbour's penalty table through
  its cell, the accumulator through the stack argument), not from the kernel's flags or the return value, so it does not
  borrow the spec's model of which way out writes what: each must come out of the lifted routine as the kernel's answer
  leaves it, unchanged where the answer writes nothing. A destination it cannot read is left out, never the compare of
  x0 and the registers, and so are the bytes of a destination the answer does not write that lie in the routine's own
  frame (dead at its return; the kernel declines a region it writes there). A store the kernel leaves out, or one the
  lifted routine makes where the kernel makes none, shows.
- **The loop** is entered from the end of its set-up, with nothing done. The hook binds the loop's inputs (vector
  registers, x24, x25, x27 and the frame words below x29: `game/crates/crowd/src/layout.rs`) to the kernel's call by
  meaning; the kernel returns the best score of each lane and its group's index word. After the loop, f_820e3140
  reads them in v21 and v28 (the lane with the best score, then that lane's index) and calls a leaf with the frame and
  that index; the leaf reads only its arguments and memory. The loop writes no memory while the monitor is off, and
  every other register it leaves is written again before it is read, or is callee-saved and restored at the
  routine's return. So the hook sets v21 and v28 and jumps to the way out. Check mode compares v21, v28 and what
  lives through the loop and is read after it (x19, x29, SP, FPCR), and FPSR; an answer whose way out never comes is
  counted as not compared.

## Reads

On a call it answers, a hook reads guest memory only on pages the game's routine also reads on that call (or in the
game image, which is always committed). The kernels load through the hooks' `range` resolver, a range on the path
where the routine reads it (asking reads nothing); check mode's snapshots are guarded copies (`copy_out`). The
neighbour's check mode copies wider spans than the routine loads (gaps between the bytes it reads, on the same
pages): in the reproof it raised no false alarm and caught every planted fault. No hook touches a page the routine
would not, so none can commit memory or fault where the routine would not. Writes match the routine's byte for byte.

## The hooks are hook sites

[hooks.md](../hooks.md) defines the forms. The three `crowd.*` rows of `game/sites/sites.toml` say what each is and where
it is in the supported build.

- `crowd.capsule` and `crowd.agent` are `entry` sites that can return. The capsule's signature is its frame's size
  (the kernel's reads may not meet the frame) and its first read of the candidate block, the frame's set-up between
  masked; the neighbour's is its read and test of the neighbour's weight, with one guard word for its own frame.
- `crowd.choose` is a `jump` at the branch from the loop's set-up to its head (the loop's first entry: no group done),
  to the loop's way out. Its signature is the loop head's first reads (two frame words and the times table; the word
  between, masked, uses the count of groups done, which is zero at this first entry: the loop's bound is not data, it
  always runs its 32 groups, SPEC.md 3.3): enough to find it once. Its guards are the head's other reads of the
  inputs the callback binds (two frame words, the penalty table, the monitor's cell), with the base register and the
  offset kept and the register loaded masked (but in the first word: a guard keeps one whole word, which the check
  starts from), and the way out's reads of v21 and v28, the registers the hook hands back (one whole word each). What
  the vector registers of the set-up hold is not checked by the site: it is the supported build's, as `layout.rs`
  binds it. A code mod and these sites: the crate's README (a patch of any word of a piece's routine runs that piece
  translated).
- `crowd.chooseEnd`, a `before` site at the way out, is check mode's compare. Its callback is installed only with
  `HOS_NATIVE_CROWD=check`. With `HOS_NATIVE_CROWD=0` no crowd callback is installed: every site costs a flag's load.

## The float status

As the cloth's: the kernels run with flush to zero as the guest thread has it (FPCR.FZ), behind the float-mode gate
(FPCR at its default but FZ). The capsule's and the neighbour's kernels are entered at the game's own float control
for the call's FZ
(`native_hook::fp::at_game_fz`: MXCSR `0x1F80`, or `0x9FC0` with FTZ and DAZ under FZ, the caller's word back after),
so their host arithmetic flushes as the Arm's FZ does (INTERFACE.md, "Capsule entry" and "Neighbour entry"); since
`main`'s #2235 a game thread's MXCSR already follows FZ, so on the game's threads it costs a read of MXCSR and no write.
The thread's six exception flags stay as they are: the neighbour's kernel is entered with any of them set and none is
a reason for it to decline. The choice loop's kernel sets its own word and puts the caller's back. The lift computes the game's floats with none of FPSR's cumulative flags raised
(`builder/crates/sem/src/fp.rs`), so the kernels' interface tells them every flag is set already: they report none,
and FPSR is left as it was. Check mode compares FPSR against the lifted code's (both unchanged).

## How the kernels were made

A kit was written first: `SPEC.md` (what each routine computes: the data, every case, every formula, the order of the
float operations where the bits depend on it; no instruction names, registers, addresses or branch layout),
`INTERFACE.md` and a header (arguments and results by meaning, no register of the game's), and a pass / fail check
that runs the game's own routine from the user's dump under Unicorn. The kit was written on 2026-11-21 by the crowd
session (Claude Opus), which had read the routines and written the kernels before them, and amended on 2026-12-05 by
an Opus agent (results by meaning, no register files or exit flags, an output in the game's image declined,
flush-to-zero at every point a subnormal can arise). Which registers and frame words carry each input is the hooks'
(`layout.rs`), not the kit's.

The kernel was then written on 2026-12-05 by a separate, fresh run given only the amended kit (`SPEC.md`,
`INTERFACE.md`, the header, the check's description) and the check's output: pass or fail, and for a mismatch the
case's inputs, the expected bytes and the kernel's, the same feedback the cloth's kernels were written with (#2036) and
the one the project's rules name. It was given no game code and no dump; the expected bytes of a failed case are the
only game results it could see, and only through that output. The run: Codex with gpt-6.2-astra,
run `2026-12-05_083750_codex_crowd-astra-c81898cc`, session `01a246a3-d144-7421-80da-3fe35f57e2fa`. It never saw the
earlier kernels, the game's code or its disassembly. `BRIEF.md` is the prompt it received; it took about 20 minutes
and passed the check (four seeds of 20,000 cases a routine, flush-to-zero off and on, both builds, data at 64 GB and
below 2^39). The kernels of 2026-11-21 and their interface are gone; `BRIEF-2026-11-21.md` is their brief, kept as
history.

**The capsule's kernel, rewritten for speed** (`crowd_capsule.c`, 2026-12-08). After `main`'s #2235 the lift of the
capsule routine got faster than that kernel, so the kit was revised for the capsule alone (2026-12-08, a Codex run
with gpt-6.2-astra, `speed-kit-capsule`, session `01a258b7-52f5-7423-b109-4595029a8ae7`): a speed target of 75 % of
`main` @ `0ffba5481`'s lift's time for the kernel alone, the kernel entered at the game's own float control for the
call's FZ (INTERFACE.md, "Capsule entry"), and a call whose result holds a NaN allowed to be declined ("Capsule NaNs";
SPEC.md section 1 says what that leaves to the kernel). A fresh run then wrote the capsule's kernel from that revision
alone, given only `SPEC.md`, `INTERFACE.md`, the header and the check's output: Codex with gpt-6.2-astra, run
`2026-12-08_210624_codex_speed-impl-capsule`, session `01a258c4-38e4-7972-af54-e97e2337e3bf`, about 37 minutes. Its
commands read those three files and its own candidate and nothing else (no game code, no dump, no earlier kernel, no
harness source). It passed the check (four seeds of 20,000 cases, flush-to-zero off and on, both builds, data at
64 GB and below 2^39: 0 mismatches) at 75.69 against 154.66 ns a call for `main`'s lift, the kernel alone.

**The capsule's kernel, made faster** (`crowd_capsule.c`, 2026-12-09). A Codex run with gpt-6.2-sol (`sol-capsule`,
session `01a25db1-cc55-7aa2-a7ea-78d99f120251`, about 17 minutes) took that kernel (with two small changes to its
score loop's set-up: when it decodes the candidates first, and its unroll hint) and made it faster, given `SPEC.md`,
`INTERFACE.md`, the header, the check's description and the check's output, and told not to open the check's sources
or what it builds; it kept the kernel exact against the same check (0 mismatches, no plain declines, four seeds of
20,000 cases, both builds) at 68.67 to 70.88 against about 154.5 ns a call for `main`'s lift, the kernel alone, from
73.15 at its start (its own runs). The file is as the run wrote it.

**The neighbour's kernel, rewritten for speed** (`crowd_agent.c`, 2026-12-09). After `main`'s #2235 the neighbour's
lift was faster than its kernel, so the kit was revised for the neighbour (2026-12-09, a Fable agent): the kernel
entered at the game's own float control for the call's FZ with the thread's exception flags as they are, any of them
set (INTERFACE.md, "Neighbour entry"; SPEC.md 0.4, "The neighbour's float environment"), and a call whose result holds
a NaN allowed to be declined ("Neighbour NaNs"). A fresh run then wrote the neighbour's kernel from that revision alone,
given only `SPEC.md`, `INTERFACE.md`, the header and the check's output: Codex with gpt-6.2-astra, run
`2026-12-09_053228_codex_speed-impl-neighbour`, session `01a25a93-8e11-7561-a114-410a7cf013f8`, about 57 minutes.
`BRIEF-neighbour.md` is its prompt. It passed the check (four seeds of 20,000 cases, both builds, every exception-flag
mask at entry: 0 mismatches, no plain declines) at 143.43 against 218.12 ns a call for `main`'s lift, the kernel alone.
The file is as the run wrote it. The choice loop's kernel stays in `crowd_kernels.c`, unchanged (its object code the
same as before the other two left the file).

## What was proven

1. **The kernel against the game's routines** (2026-12-05): 0 mismatches over four seeds of 20,000 cases a routine,
   flush-to-zero off and on, in the x86-64-v3 and the plain x86-64 builds, data at the game's high addresses.
2. **The hooks against the game's routines**: the crate's own callbacks (on the stand-in host, through
   `game_sites::Handler`), fed the kit's cases, against Unicorn running the game's routine from the user's dump; seeds
   11 (guest data at 64 GB) and 31 (just below 2^39), 20,000 cases each, the cases' FPCR 0, FZ and other modes:
   0 mismatches. For the two whole functions every compared byte of memory, x0, x19-x30, SP and the low halves of
   v8-v15, and every other register and FPSR as given; a declined call wrote nothing. For the loop, v21 and v28 at the
   way out, every other register and all memory as at the site, and Unicorn run on from the way out with the hook's
   registers ends the routine as the game does.
3. **In the game** (2026-12-06): `HOS_NATIVE_CROWD=check`, in a build with every native area merged and every native
   switch at `check`, a few minutes each in the child Market and child Kakariko: 0 mismatches. (Check mode then
   compared each way out's own destinations; its compare of every destination has not run in the game yet.)
4. **Speed**: an A/B within one run at a 60 fps cap, the process's CPU time split by side (A/A noise about ±1 %): 2.21 %
   less CPU with the crowd on than with it off (2026-12-06, all three pieces on, before `main`'s #2235). After #2235
   (`main` @ `fe0f4577d`, its lifted float code without the per-operation NaN checks) an offline bench (main's own
   object of the unit against the kernel, 2,000 kit cases, 51 interleaved rounds, medians) found the capsule slower
   (191.65 against 155.54 ns a call, the kernel alone against `main` @ `fe0f4577d`'s lift, offline bench), left unwired,
   and the agent slower (379.05 against 219.56 ns a call, the kernel alone against `main` @ `fe0f4577d`'s lift, offline
   bench), left unwired; the choice loop stays wired. The capsule is wired again on its new kernel (5), the neighbour on
   its new one (6).
5. **The capsule's new kernel** (2026-12-08): the kit's check, 0 mismatches over four seeds of 20,000 cases, both
   builds, flush-to-zero off and on, data at 64 GB and just below 2^39, with the revised kit's extra cases (NaN payloads
   in the incoming accumulator, an output in the game's image). Its hook, the crate's own callback on the stand-in
   host (as in 2) fed the kit's cases against Unicorn: 0 mismatches over four seeds of 20,000 cases (64 GB and just
   below 2^39), the cases' FPCR as drawn, at FZ alone and at 0 alone, with the thread's MXCSR at the host's default and
   following FZ as a game thread's does; check mode on two seeds, 0 mismatches, and a lifted-side change planted in a
   destination the answer leaves alone caught every time. Speed through the production hook (the branch's lift of the
   routine with the site and the release callback, against `main` @ `0ffba5481`'s own object of the routine, 320
   ordinary inputs on which both agree on every observable byte and the hook answers each, the thread's MXCSR as a game
   thread's, one pinned core, interleaved arms, five trials of 28 rounds, medians): faster (113.03 against 153.01 ns a
   call); the site's flag alone (the branch, site off) 159.35. The hook counts a plain call in one publication of its two
   or three counts (`stats::plain`): the earlier per-call publication of every count cell cost about 60 ns a call.
6. **The capsule's faster kernel and the neighbour's new one** (2026-12-09), each file as the crate compiles it: the
   kit's check, 0 mismatches over four seeds of 20,000 cases a routine, both builds, flush-to-zero off and on, data at
   64 GB and just below 2^39, no plain declines (capsule: answered 16,024, 16,191, 15,989 and 16,065; neighbour, entered
   with every exception-flag mask: 16,283, 16,142, 16,139 and 16,266); the choice loop's file, unchanged, the same
   (14,540, 14,618, 14,539 and 14,542 answered). Speed through the production hook as in 5 (the branch's lift with the
   site and the release callback against `main` @ `0ffba5481`'s own object of the routine, 320 ordinary inputs on which
   main, the site off and the hook agree on every observable byte and the hook answers each, the thread's MXCSR as a
   game thread's, one pinned core, interleaved arms, five trials of 28 rounds, medians; a busy PC, 13 to 27 % load):
   the capsule faster (107.14 against 152.79 ns a call; site off 158.92), the neighbour faster (203.57 against 239.45;
   site off 243.28), so the neighbour's `crowd.agent` row and callback come back. The kernels alone (the kit's bench:
   main's object against the kernel, 2,000 cases, 51 interleaved rounds, medians): capsule 69.17 against 154.49,
   neighbour 143.64 against 219.63.

The offline check (1 and 2) is not in this repository: it needs a dump of the game.

## Testing

1. `cargo test -p crowd`: the hooks on the stand-in host (what each stores and hands back against its kernel on the
   same bytes, the declines and their reasons, `HOS_AB`, flush-to-zero, check mode's compare and the planted faults
   it must catch (a wrong byte, a store left out, a wrong index from the loop), the counts' lines, the interface's
   layout). Where a site is placed is checked by `cargo test -p sites` and
   `longshot-builder dev sites`.
2. A build, then the game with `HOS_NATIVE_CROWD=check` where townspeople walk (the child Market): every `MISMATCHES`
   count in the `crowd` lines must be 0; the `crowd declines` lines at the close say why calls ran lifted.
3. Speed: main against the change, and the change with `HOS_NATIVE_CROWD=0` against main; `HOS_AB=HOS_NATIVE_CROWD=0`
   flips it within one run.

## Open points

- Not yet run on Linux.
