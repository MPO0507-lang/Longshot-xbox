# Native animation: seven pieces of the skeletal animation, and the whole model pass

The `BRIEF*` and `*-as-given*` files stay as given to record what each kernel writer received, and each kit's `SPEC.md` and `INTERFACE.md` are the current reference.

The game's skeletal animation (NintendoWare g3d's, under every animated model: the player, the townspeople, the
enemies) runs two pieces on host kernels behind `HOS_NATIVE_ANIMATION`, a bone's curves and the bone matrices. The two
additive blends, the rotation rows, the palette and the world matrices have kernels and hooks but are unwired: each is
slower than `main`'s lift (below, "Unwired"). A model's whole animation pass, which calls those pieces, runs on one more
kernel behind its own switch, `HOS_NATIVE_ANIMATION_PASS` ([The model pass](#the-model-pass)).
The kernels were written from behavioural specs, and each hook hands back only what is read after it.
This page says how the kernels were made, how they are hooked, what was proven, and how to test a change. The kernels
are `game/crates/animation/kernels/anim_*.c`, C compiled into the game's Rust by the crate's `build.rs`; the hooks are
the Rust of `game/crates/animation/src/` (`lib.rs`'s top comment is the short version).

## The pieces

| Piece (folder) | Game routine | Site | What the hook hands back |
|---|---|---|---|
| Additive blend of one bone, rotation as three angles (`rotations`) | f_814f6c60, whole | unwired | the bone's blended record (its first 0x48 bytes) |
| The same blend, rotation a quaternion or three angles (`rotations`) | f_814f7080, whole | unwired | the same |
| A bone's rotation as its local matrix's three rows (`rotations`) | f_814f5430, whole | unwired | the 48 bytes of rows, x0 = 1 |
| One bone's curves at a frame (`curves`) | f_814f0620, whole | `animation.curves` (entry, can return) | each curve's cache record (where it changes) and value |
| A model's skinning matrix palette (`palette`) | the two loops of f_81500200 | unwired | the palette, x10 |
| The bones' world matrices (`world`) | f_81501180, whole | unwired | the world matrices of the bones given |
| The bones' records to local matrices (`bones`) | f_814f9460, whole | `animation.bones` (entry, can return) | the output records |
| A model's whole animation pass (`pass`) | f_802c7420, whole | `animation.pass` (entry, can return) | every byte the pass writes |

These routines run on the game's worker threads (the animation stage and the NPC jobs). The unwired pieces and any
call the curves', the bone matrices' or the model pass's kernel declines run lifted.

## The curves: faster on their new kernel

The curves were unwired after #2235 (their first kernel slower than the lift, below). Their kit was revised for speed on
2026-12-08, widened on 2026-12-09 to the exception flags a game thread's MXCSR already holds, a kernel written from
it, and that kernel sped up the same day from the same kit; the crate's is the sped-up one ("How the kernels were
made"). Through the production hook (the branch's lift of the routine with the site and the release callback, against
`main` @ `0ffba5481`'s own object of the routine; 270 ordinary inputs on which main, off and on agree on every
observable byte, each answered; every arm at the game thread's MXCSR for the case's FZ, carrying prior exception flags
as the widened kit's mix has them, two of every three calls a flag other than inexact; one pinned core, interleaved
arms, five trials of 28 rounds, medians, the same sign in every trial; total CPU 14 to 35 %): faster (100.79 against
146.14 ns a call); the site's flag alone (the branch, site off) 147.28. The kernel alone, the kit's bench: 74.41
against 195.50 ns a call. The kernel it replaced gave 129.58 against 146.51 through the same hook (and the same verdict
at two more code layouts, every function moved by 720 and by 4,432 bytes); the kernel of 2026-12-08, through the same
hook with no prior flags, gave 106.23 against 145.93, but declined two thirds of the game's calls (below). The bone
matrices, timed on 2026-12-08: 2,074.61 against 6,892.99 ns a call (off 6,851.36).

## Unwired

Since `main` @ `fe0f4577d` took #2235 (`LONGSHOT_FP_NATIVE`) its lifted float code is two to five times faster. The
offline bench (`main`'s own object of the routine against the kernel, 2,000 kit cases, 51 interleaved rounds, median
ns a call, before the hook's own cost and the float-control guard):

- the blend: slower (38.10 against 16.52 ns a call, the kernel alone against `main` @ `fe0f4577d`'s lift, offline
  bench), left unwired;
- the blend with a quaternion: slower (28.64 against 19.67 ns a call, the kernel alone against `main` @
  `fe0f4577d`'s lift, offline bench), left unwired;
- the curves' first kernel: slower (275.30 against 267.24 ns a call, the kernel alone against `main` @ `fe0f4577d`'s
  lift, offline bench), left unwired until its new kernel (above);
- the world matrices' first kernel: slower (596.74 against 488.31 ns a call, the kernel alone against `main` @
  `fe0f4577d`'s lift, offline bench), left unwired.

In that bench the rotation rows' kernel alone is faster (29.91 against 44.78 ns a call). The production-hook timing
(`main`'s object against the release callback with the float-control guard, every arm at the game thread's MXCSR for
the case's FZ; three interleaved trials of 28 rounds, the same sign in every trial; median ns per answered call):

- the rotation rows: slower (51.20 against 41.92 ns a call, the production hook against `main` @ `fe0f4577d`'s lift),
  left unwired;
- the palette: slower (297.57 against 97.07 ns a call, the production hook against `main` @ `fe0f4577d`'s lift), left
  unwired;
- the world matrices on their kernel of 2026-12-09: slower (403.53 against 269.94 ns a call, through the production
  hook against `main` @ `0ffba5481`'s lift), left unwired; the kernel alone is faster (345.43 against 479.94 ns a call,
  its kit's bench against the same lift, about 27 bones a call). The hook's timing restored the site in its scratch
  copy alone, on 320 ordinary inputs on which main, off and on agree, each answered, the kit's mix of prior exception
  flags, five trials of 28 rounds, the same sign in every trial, total CPU 15 to 24 %; site off 263.51. The kernel it
  replaced gave 459.27 against 269.80 through the same hook.

The bone matrices stay wired, and the curves are wired again on their new kernel (above). An unwired piece has no site
and no callback: the game runs its translated code, as on `main`. Its kernel, its hook and their tests stay in the
crate, the tests calling the hook directly.

## What a hook hands back

The rule, from the review of #2036: memory, the return value and the callee-saved registers are what a caller can see.
A hook writes those and what the rest of its own routine reads, and no other register and no flags.

- **The whole functions' hooks** (wired: the curves and the bone matrices; the unwired ones' hooks alike) store what the
  routine stores, in its order, and set x0 where the routine returns a value (the rotation rows' 1; the others return
  nothing, and the world matrices never write x0). A range the answer writes must be accepted by the hook's `store`
  resolver (in the guest window, no byte in the game's loaded image) or the call is declined before anything is
  written.
- Everything else a routine leaves (its scratch registers, the flags) is dead at its return. How that was found: every
  call site of each routine (its direct calls and tail branches, and the data words that hold its entry: the g3d tables
  it is reached through), then a data-flow walk over the game's code from each return, both ways at each branch, up
  through the callers' own returns to their callers (one to three levels), each register a routine may leave otherwise
  marked: no read of one before a write. The blends: their four direct callers (f_814f59a0, f_814f5a60, f_814f63a0,
  f_814f64a0, which the g3d blend tables reach from f_802c83c0's tail jump, called from f_802c6ac0 and f_802c7420) and
  f_814f9000's three calls through the blend table. The rotation rows: the two calls through the converter slot, in
  f_802c8520 and f_814f5000. The curves: their twelve calls in f_814f3500, f_814f3620, f_814f3900 and f_814f3d80, and
  those routines' callers through the calc table (f_802c73c0, then f_802c6ac0 and f_802c7420). The world and bone
  matrices: their kits' port notes found the same by the same method (f_81501180 is a tail branch of f_81500960, reached
  from f_802ca820, f_802ce300 and f_802cf7f0; f_814f9460 a tail branch of f_802c8380, called from f_802c6ac0 and
  f_802c7420). At a later call an argument register not written since the return is not that call's argument (each
  callee reads only the arguments its caller sets).
- **The palette's loops** are entered just after the call that returns the palette's buffer, nothing done. The hook
  binds the model object (x19) and the buffer (x0) to the kernel's call; the kernel computes every matrix of the
  palette into a buffer of the thread's, and the hook stores them at the palette's buffer. After the loops f_81500200
  reads one value they leave: x10, the model's index (w20) sign-extended, which every way through the loops sets and
  which the hook sets. The other registers the loops write are written again before they are read, or reach the
  routine's return unread (its callers, through the thunk f_8002a5a0 from three places, write them first).

**Reads.** On a call it answers, the hook reads guest memory only on pages the game's routine also reads on that call
(or in the game image, which is always committed). It may copy whole spans whose ends the routine reads, so it can
read some bytes the routine skips, but it never touches a page the routine would not, so it cannot commit memory or
fault where the routine would not. Writes match the routine's byte for byte. The bone matrices' hook copies its
inputs in three spans in the usual call (the header's two words, the weights through the last, the output records'
header words), and reads bytes between them that the routine skips; an audit against the routine in Unicorn found
every page they touch read by the routine on that call. The rotation rows' hook reads only bytes the routine reads,
audited the same way. The crate's README says how each hook reads.

## The hooks are hook sites

[hooks.md](../hooks.md) defines the forms. The two `animation.*` rows of `game/sites/sites.toml`, `animation.curves`
and `animation.bones`, say what each is and where it is in the supported build; `animation.pass` after them is the model
pass's ([The model pass](#the-model-pass)).

- The wired whole functions are `entry` sites that can return. The curves' signature is the routine's read of the
  curve count, its guards its reads of the frame, the result and the cache records (four words in all); the bone
  matrices' signature is a short unique run of the routine's words (two) at a read of an argument its callback binds,
  its guard its read of the output records (three words in all).
- The callback is installed only in the game build whose addresses `layout.rs` names (e0f3ccfa): the row could place
  the routine in another build, but the hook's addresses are that build's. With `HOS_NATIVE_ANIMATION=0` no callback
  of the leaf pieces is installed (the model pass follows `HOS_NATIVE_ANIMATION_PASS`): the site costs a flag's load.
- The unwired pieces' rows are gone from the table (the curves' came back with their new kernel). As they were: the
  rotation rows an `entry` site (signature and guards at its reads of the two coefficient cells and its first store of
  the rows), `animation.palette` a `jump` just after the call that returns the palette's buffer, to the loops' way out,
  and `animation.paletteEnd`, a `before` site at the way out, check mode's compare of the palette.

A code mod and these sites: the crate's README.

## The float status

As the cloth's: the kernels run behind the float-mode gate (FPCR at its default but FZ), FZ as the guest thread has it
(the world and bone kernels take it; the curves' kernel runs under it; the other specs decline every call whose bits it
could change). The curves' and the world matrices' kernels are entered at the game's own float control for the call's
FZ (`native_hook::fp::at_game_fz`: MXCSR `0x1F80`, or `0x9FC0` with FTZ and DAZ under FZ, the caller's word back
after), the word their proofs had (`curves/INTERFACE.md` and `world/INTERFACE.md`); since #2235 a game thread's MXCSR
already follows FZ, so on the game's threads it costs a read of MXCSR and no write. The thread's six exception flags
come in as the thread has them, from its earlier work: those kernels answer under any of them as with none, and leave
them set (their kits' checks enter cases with prior flags; a crate test runs each hook from all 64). The other kernels
run inside `native_hook::fp::at_default`, at the default word their proofs had. The lift computes the game's
floats with none of FPSR's cumulative flags raised (`builder/crates/sem/src/fp.rs`), so the kernels'
interfaces tell them every flag is set already: they report none, and FPSR is left as it was. (The specs of the
blends, the rows, the curves and the palette say the caller calls them only with FPSR's "inexact" already set: that is
this, and nothing they compute reads FPSR.) Check mode compares FPSR against the lifted code's (both unchanged).

## How the kernels were made

Five kits, one a kernel file. A kit is `SPEC.md` (what the routine computes: the data, every case, every formula, the
order of the float operations where the bits depend on it; no instruction names, registers, addresses or branch
layout), `INTERFACE.md` and a header (arguments and results by meaning, no register of the game's), and a pass / fail
check that runs the game's own routine from the user's dump under Unicorn (its `HARNESS.md` and `check.py`, not in the
repository: they need the game).

- The kits of the blends and the rotation rows (`rotations`), the curves and the palette were written in November by
  the animation session (Claude Opus), which had read the routines and written kernels for them before; they were
  cleaned in December (everything about an earlier kernel taken out), and those earlier kernels are gone. The world
  and bone matrices' kits were written on 2026-12-05 by Opus agents of the project's run, each from the routine alone,
  and reviewed by a second model (Grok). The session ids of the kit writers were not recorded.
- Each kernel was then written on 2026-12-05 by a separate, fresh run given only its kit (`SPEC.md`, `INTERFACE.md`,
  the header, the check's description) and the check's output: pass or fail, and for a mismatch the case's inputs, the
  expected bytes and the kernel's, the same feedback the cloth's kernels were written with (#2036). It was given no
  game code, no dump, no earlier kernel. `BRIEF.md` in each folder is the prompt it received.
- The curves' kit as first given told the kernel's writer how many read ranges a reference implementation keeps, an
  implementation's detail, not the routine's, and that first kernel took the same capacity. The detail was taken out
  of the kit, the first kernel retired, and the curves kernel written again on 2026-12-05 by a second fresh run that
  saw only the corrected kit (`curves/SPEC.md` and `INTERFACE.md` as they stand, so the folder has no as-given copy).
- The world kit was amended on 2026-12-05 after a review found a class where the lift and the Arm differ: under
  flush-to-zero the Arm flushes an operation whose exact value lies below the smallest normal, the lift rounds first
  and flushes only a subnormal result (`builder/crates/sem/src/fp.rs`), so an exact value in [2^-126 - 2^-150, 2^-126)
  gives zero on the Arm and 2^-126 in the lift (a copied parent column of 2^-126 times a scale of 1 - 2^-24). The hook
  must give the lift's bytes, so the kit now declines that class (`world/SPEC.md` 0.5, `ANIM_WORLD_NARROW`). The first
  world kernel was retired, and so was an amendment of it: that run was given the first kernel along with the amended
  kit, which the project's rules forbid (a kernel's writer sees the kit and the check's output only). The next kernel
  was written by a fresh run from the amended kit alone (`world/BRIEF-2026-12-05.md`) and passed its check
  (`INTERFACE-as-given.md` is the interface that run saw); it was in the crate until 2026-12-09 (below).
- On 2026-12-07 the world interface gained a required decline, `ANIM_WORLD_NAN`: since #2235 (`LONGSHOT_FP_NATIVE`)
  main's lift gives x86's NaN bits where an operation makes a NaN, not the Arm's that SPEC.md 0.3 describes, so a call
  in which an operation gives a NaN must run lifted. The decline was added to the crate's kernel directly (it only
  narrows which calls are answered, and every other path of the kernel is as written), and proven offline against the
  game's routine in Unicorn, which decides from its own runs whether the routine computes a NaN into the matrices it
  writes (a rerun with FPCR.DN set) and requires a decline there.
- **The curves' kernel, rewritten for speed** (2026-12-08). After #2235 the lift of the curves routine got faster than
  their first kernel, so the kit was revised for speed (2026-12-08, a Codex run with gpt-6.2-astra,
  `2026-12-08_205220_codex_speed-kit-curves`, session `01a258b7-59ca-7a42-8de0-6a08101810a1`): a speed target of 75 %
  of `main` @ `0ffba5481`'s lift's time for the kernel alone, the kernel entered at the game's own float control for
  the call's FZ (`curves/INTERFACE.md`), and a call whose curve values or cache floats would hold a NaN allowed to be
  declined (`curves/SPEC.md` section 1). A fresh run then wrote the kernel from that revision alone, given only
  `SPEC.md`, `INTERFACE.md`, the header and the check's output (`curves/BRIEF-2026-12-08.md`): Codex with
  gpt-6.2-astra, run `2026-12-08_210622_codex_speed-impl-curves`, session `01a258c4-31b2-7c30-9853-01fcd361f5fe`, about
  39 minutes. Its commands read those three files and its own candidate and ran the check, nothing else (no game code,
  no dump, no earlier kernel, no harness source). It passed the check (four seeds of 20,000 calls, flush-to-zero off
  and on, every build the interface names, data at 64 GB and just below 2^39: 0 mismatches, no plain declines; the
  builds without FMA decline every call) at 99.77 against 201.27 ns a call for `main`'s lift, the kernel alone. The
  first curves kernel is gone, and its brief is `curves/BRIEF-2026-12-05.md`.
- **The curves' kernel, again** (2026-12-09). Wired, that kernel compared 0 mismatches in the game but declined 64 to
  68 % of its calls: a game thread's MXCSR keeps the exception flags of its earlier work (`at_game_fz` carries them in,
  as it must: it writes no MXCSR on the game's threads), the kit's check had entered every call with none, and the
  kernel took a prior flag other than inexact for one of its own. The kit was widened to the game's entry state
  (a Codex run with gpt-6.2-astra, `2026-12-09_005856_codex_speed-kit-curves-widen`, session
  `01a25999-1ce4-7963-8cd8-5ad0d03a8f21`): any of the 64 combinations of the six flags at entry, the answer the same as
  with none, the flags left set (`curves/SPEC.md` section 1, "Host status at entry", and `curves/INTERFACE.md`); its
  check runs every case clean and again with two of every three entries carrying a prior flag other than inexact, a
  decline of an ordinary call under either a failure. That kernel failed it (26,413 plain declines). A fresh run
  wrote the kernel in the crate from the widened kit alone (`curves/BRIEF.md`): Codex with gpt-6.2-astra, run
  `2026-12-09_011816_codex_speed-impl-curves2`, session `01a259aa-d14b-7ab1-9e29-25affdddea20`, about 41 minutes. Its
  commands read the kit's `SPEC.md`, `INTERFACE.md` and header and its own candidate and ran the check, nothing else
  (no game code, no dump, no earlier kernel, no harness source). It passed the check (four seeds of 20,000 calls, every
  build, clean and mixed entry flags: 0 mismatches, no plain declines, the same answers under both) at 118.93 against
  199.56 ns a call for `main` @ `0ffba5481`'s lift, the kernel alone at the mixed flags. The file is as the run wrote
  it (line endings aside); the kernel of 2026-12-08 is gone, and its brief is `curves/BRIEF-2026-12-08.md`.
- **Speed passes** (2026-12-09). The world kit was revised for speed and for the game's entry state as the curves' had
  been (the kernel entered at the game's float control for the call's FZ with any prior flags, a call whose stored
  floats an operation makes or carries a NaN into allowed to be declined: `world/INTERFACE.md`), and a fresh run wrote
  a kernel from it (`world/BRIEF.md`: Codex with gpt-6.2-astra, run `2026-12-09_053239_codex_speed-impl-world`,
  session `01a25a93-b4c2-7013-80d7-bf6c5e092ba7`). Each of the two kernels, the curves' above and that one, was then sped up by
  a run told to make that existing kernel faster, given only it, its kit's `SPEC.md`, `INTERFACE.md`, header and
  `HARNESS.md`, and the check's output, and told not to open the check's sources or the folder holding its machine
  translation of the game's routine: the world kernel by Codex with gpt-6.2-sol (run
  `2026-12-09_200424_codex_sol-world`, session `01a25db1-d2d6-7af3-acf5-5a6f3d1ed331`), the curves' kernel by a Codex
  run with gpt-6.2-sol (`2026-12-09_115149_codex_bench-curves-sol`, session `01a25bee-d7e9-7a43-b0e9-9c368052f67b`) and
  then a second pass given that run's report (the prompts: `world/BRIEF-speed.md`, `curves/BRIEF-speed.md`). The
  crate's `anim_curves.c` and `anim_world.c` are the passes' files (line endings aside).
- Each other folder holds the kit as it stands (`SPEC.md`, `INTERFACE.md`) and, beside it, the wording the kernel's
  writer was given (`SPEC-as-given.md`, `INTERFACE-as-given.md`). After those kernels were written, spec reviews
  clarified their kits' wording on 2026-12-05 (and the headers' comments, in the kits; the crate keeps the headers the
  kernels were built with, whose declarations are the same). The rotations' check also gained a case it had missed (both
  of the angle path's cosine folds on one angle, where the game flips the sign once); the kernel passes it. Those edits
  change no behaviour: the kernels pass their kits' checks under either wording.

| Folder | Kernel | Run (model) | Session |
|---|---|---|---|
| `rotations` | `anim_rotations.c` | `2026-12-05_071838_codex_anim-a-astra-e5a7113c` (Codex, gpt-6.2-astra) | `01a2465b-4e87-7851-a05f-0d11d22ec980` |
| `curves` | `anim_curves.c` | sped up from `2026-12-09_011816_codex_speed-impl-curves2` (Codex, gpt-6.2-astra) by `2026-12-09_115149_codex_bench-curves-sol` (Codex, gpt-6.2-sol) and a second pass (retired: `2026-12-08_210622_codex_speed-impl-curves`, gpt-6.2-astra, and the first, `2026-12-05_112702_codex_anim-b-2-sol-d19e58db`, gpt-6.2-sol) | `01a259aa-d14b-7ab1-9e29-25affdddea20`, `01a25bee-d7e9-7a43-b0e9-9c368052f67b` |
| `palette` | `anim_palette.c` | `2026-12-05_084726_codex_anim-c-sol-1e39916f` (Codex, gpt-6.2-sol) | `01a246ac-99c6-7352-aa22-3ab29ec457c1` |
| `world` | `anim_world.c` | `2026-12-09_053239_codex_speed-impl-world` (Codex, gpt-6.2-astra), sped up by `2026-12-09_200424_codex_sol-world` (Codex, gpt-6.2-sol; retired: `2026-12-05_162955_codex_world-fresh-astra-ced550ef`, gpt-6.2-astra) | `01a25a93-b4c2-7013-80d7-bf6c5e092ba7`, `01a25db1-d2d6-7af3-acf5-5a6f3d1ed331` |
| `bones` | `anim_bones.c` | `2026-12-05_093205_codex_bones-sol-9a6a2dda` (Codex, gpt-6.2-sol) | `01a246d5-7ba9-7a62-a066-232f8fa5d77f` |

Each of the 2026-12-05 runs took 8 to 21 minutes and passed its check (four seeds of 20,000 cases a routine,
flush-to-zero off and on, every build the interface names, data at 64 GB and just below 2^39). The kernels are in the
crate as they were written (line endings aside).

## What was proven

1. **Each kernel against the game's routine**: its kit's check, above.
2. **The hooks against the game's routines**: the crate's own callbacks (on the stand-in host, through
   `game_sites::Handler`), fed each kit's own cases and its Unicorn run of the game's routine on the user's dump: seed
   11 with the data at 64 GB and seed 31 just below 2^39, 20,000 cases a piece, the cases' FPCR 0, FZ and other modes:
   0 mismatches, each piece answering between 60 % (the curves) and 86 % (the world matrices) of its cases (at least
   12,000 a seed). A case the hook answered: the routine returned in Unicorn, every byte of the regions it may write
   (found from its arguments) equal to Unicorn's, the hook's registers as given but what it hands back (x0 = 1 for the
   rows, x10 for the palette, equal to Unicorn's), Unicorn's callee-saved registers as given, and the hook's FPSR
   unchanged. Unicorn's FPSR is not compared: the Arm raises cumulative flags the lift does not (on 5 to 35 % of the
   answered calls); the hook leaves FPSR as the lift does, and check mode compares the two in the game. A declined case:
   nothing written, every register as given. (This proof predates the hooks' narrower writes and frame guard of the
   review's round, the palette resolver, accounting and bone weight changes, and the bone and rotation-row reads of
   the fix round; it has not been run again on the current head, but for the bone matrices: their hook on its current
   reads, 2026-12-06, the same seeds and placements, FZ on and off: 0 mismatches, 15,938 to 16,036 cases answered a
   run.)
3. **In the game**: the check run of 2026-12-06 on `native/all` (all nine native areas merged), every native switch
   at `check`, child Market and child Kakariko, a few minutes each: 0 mismatches. It predates the fix round's bone
   and rotation-row reads.
4. **CPU time**: an in-game A/B at a 60 fps cap, process CPU split by A/B side (A/A noise about ±1 %): animation
   −0.95 %, against `main` before #2235 and with the rotation rows, the curves, the palette and the world matrices
   wired; owed again.
5. **The curves' new kernel** (2026-12-09): the widened kit's check on the crate's file, 0 mismatches over four seeds of
   20,000 calls, every build, flush-to-zero off and on, data at 64 GB and just below 2^39, with the kit's NaN-result
   and entry-status cases, every case entered clean and again with prior flags (two of every three entries a flag other
   than inexact): no plain declines, the same answers under both (11,189 to 11,418 a seed), the builds without FMA
   declining every call; a planted fault (one curve value one bit off) failed it. Its hook, the crate's own callback on
   the stand-in host (as in 2) fed the widened kit's cases against Unicorn: four seeds of 20,000 calls (64 GB and just
   below 2^39), the cases' FPCR as drawn, the thread's MXCSR following FZ as a game thread's does, once with no prior
   flag and once with the kit's mix of prior flags (and once more with the mix at the host's default word): 0
   mismatches, 12,080 to 12,379 calls answered a seed, the same calls with the flags as without (with a flag other than
   inexact: 8,044 to 8,246 of 13,338 to 13,353 calls answered; without one: 4,036 to 4,144 of 6,670 to 6,677), the
   thread's control bits and prior flags as they were after every call; check mode on two seeds with the mix, 0
   mismatches (12,379 and 12,278 compared), and a lifted-side change planted in a destination caught every time (2,562
   and 2,540). Speed: above, "The curves: faster on their new kernel". The kernel of 2026-12-08 had the same proof with
   no prior flags (12,149 to 12,419 answered a seed); in the game it declined 64 to 68 % of the calls.
6. **The sped-up kernels** (2026-12-09), the kits' checks on the crate's files. The curves': four seeds of 20,000
   calls, every build, clean and mixed entry flags: 0 mismatches, no plain declines, the same answers under both
   (11,236 to 11,422 a seed), the builds without FMA declining every call. The world matrices': four seeds of 20,000
   cases, the x86-64-v3 and the plain x86-64 builds, data at 64 GB and just below 2^39, FPCR as drawn, every case
   entered at the game's word for its FZ with one of the 64 flag combinations: 0 mismatches, 16,154 to 16,260
   answered a seed (x86-64-v3), no plain case declined, every call of the flush boundary class declined. The hooks' run against Unicorn (2) and the in-game check (3) are
   owed on these kernels.

The checks are not in this repository: they need a dump of the game.

## The model pass

f_802c7420 is a model's whole skeletal animation pass: for each bound skeleton group it samples the layers' clips where
their clocks moved (each bone's curves), blends several layers into the pose's accumulators and normalises them, builds
the bones' local matrices, or scatters one layer's results straight into the output bones; then it clears the flags of
the secondary and material records. Its kernel, `kernels/anim_pass.c`, does all of that itself (calling the crate's
blend and rotation-row kernels for the values its own paths do not cover), so when the pass answers the curves' and
the bone-matrix sites inside it (the leaf sites wired) are not reached; when it declines (game code to call, a value
outside its class, a range it may not touch), the lifted pass runs from its entry with those hooks as
`HOS_NATIVE_ANIMATION` says.

- **The site**: `animation.pass`, an entry that can return. Its signature is the routine's keeping of the model, its
  read of the bindings' source and its keeping of the passes (three words at +0x34); its guard, its read of the model's
  animation state and the test that ends a model with none (two words at +0).
- **What it hands back**: memory only. The pass returns nothing. Four of its 21 call sites (in f_802ca820, f_82c3d740,
  f_83b08450 and f_826c4b00) were walked from the return over the game's code, both ways at each branch and two levels
  up: no caller-saved register and no flag is read before it is written. The kit's port notes found the same for all 21.
- **The interface**: the kernel reads guest memory in whole spans the hook serves in place (`view`: one check and one
  pointer a span, a few a pass; the game image is readable without asking), keeps its own copy of what the pass
  changes in a store the hook lends it, and returns the bytes the pass writes as one list of runs. The hook checks the
  whole list, then publishes it, or nothing. A model whose pass declined runs lifted without the kernel for its next
  seven calls (the crate's README, "The model pass").
- **Reads.** On a call it answers, the hook reads guest memory only on pages the game's routine also reads or writes
  on that call (or in the game image, which is always committed). A view may cover bytes the routine skips, but never
  a page the routine would not touch, so the hook cannot commit memory or fault where the routine would not. Writes
  match the routine's byte for byte.
- **Code mods.** The pass answers only where its code is the game's own, as the other pieces: its spans are the pass
  and every routine of main its kernel stands in for (41: the routines the game's pass ran on the returning cases of
  its kit, 80,000 generated models in Unicorn with a hook on every block, and the curve evaluators those models did not
  reach). A patch of any of them runs the pass lifted. The method entries it reads from the game's tables are compared
  with the ones it knows besides: a mod that swaps a table entry runs lifted.

### How it was made

The kit (`pass/SPEC.md`, `pass/INTERFACE.md`, the header `anim_pass.h`) was started by a Codex session (gpt-6.2-astra,
`01a24abe-7695-7b81-90b4-579b48d08696`), which stopped when its disk filled; a Claude Opus 5.5 worker of the project's
run finished it and proved its reference, and another Claude Opus 5.5 worker amended it on 2026-12-06 so that an
editable view publishes only bytes the pass writes and reads stay on the pass's pages. That interface took a request
of the hook for each field, and the hook's share cost more than the kernel saved (a fresh model's pass measured
24,256 ns through it against main's 17,840). A third Claude Opus 5.5 worker amended the kit the same day for bulk
access: whole spans served in place, the image readable without asking, a private store, and the writes returned as
one list.

The kernel was written by a fresh Claude Fable 5.2 session (`5ead0b70-3f3a-4a16-9b52-1c9e0456771b`) given only the
kit's public files (`SPEC.md`, `INTERFACE.md`, the headers, the check's description) and the check's output;
`pass/BRIEF.md` is its prompt. Its session log shows it opened those files and its own, and one file outside its
folder: the saved output of its own check run. It passed the kit's check: four seeds of 20,000 models, the data at
64 GB and just below 2^39, flush-to-zero off and on, both builds the interface names, 640,000 comparisons of values,
the bytes written and the pages read, 0 mismatches; the same check run again apart from the session passed too. The
kernel is in the crate as it was written (line endings aside). It leaves on a decline with `longjmp`; the crate's
build names mingw's plain one for it (`build.rs`), which the proof below ran with.

### What was proven

- **The hook against the game's pass**: the crate's callback on the stand-in host, fed the kit's own cases and its
  Unicorn run of the game's pass on the user's dump: seeds 11 and 31, 20,000 models each, the data at 64 GB and just
  below 2^39, flush-to-zero off and on, two rounds: 0 mismatches in 320,000 cases, 11,522 answered a run. A run that
  keeps the hook's memory of declined models across cases (the kit reuses model addresses) is exact too. An answered
  case: the routine returned and needed no decline, every byte of the 64 KiB data arena equal to Unicorn's, the bytes
  the hook published exactly the bytes the routine stored (stores of unchanged values included), every page the kernel
  viewed one the routine read or wrote or the game image, the registers and the stack untouched. A declined case:
  nothing written. Three altered copies of the hook were caught by the same proof (seed 12, 3,000 models, 1,726
  answered): one that left the last run of the list unstored (1,652 cases failed, as values), one that stored each run
  a byte longer (1,652, as the write set) and one that stored a run that follows another on its page 8 bytes away
  (1,513, as values).
- **The bench's models**: the 128 ordinary models of the production timing (the kit bench's recipe: one and two
  layers, fresh and cached clocks, 48 to 80 bones, both placements, FZ) through the same proof: 128 answered, 0
  mismatches.
- **Check mode**: the crate's tests plant a wrong byte, a byte the pass never writes published with its own value, and
  a write left out; each is a mismatch.
- **In the game**: owed (a check run, and the CPU time against main).

## Testing

1. `cargo test -p animation`: the hooks on the stand-in host (what each stores and hands back against its kernel on
   the same bytes, the declines and their reasons, `HOS_AB`, flush-to-zero, check mode's compare and the planted faults
   it must catch (a wrong byte, a write left out, a write added, a wrong x10), the counts' lines, the interfaces'
   layout). Where a site is placed is checked by `cargo test -p sites` and `longshot-builder dev sites`.
2. A build, then the game with `HOS_NATIVE_ANIMATION=check` where many models move (the Market): every `MISMATCHES`
   count in the `animation` lines must be 0; the `animation declines` lines at the close say why calls ran lifted. The
   model pass alike with `HOS_NATIVE_ANIMATION_PASS=check` and its `animation pass` line.
3. Speed: main against the change, and the change with `HOS_NATIVE_ANIMATION=0` against main;
   `HOS_AB=HOS_NATIVE_ANIMATION=0` flips it within one run (`HOS_AB=HOS_NATIVE_ANIMATION_PASS=0` the pass's).

## Open points

- A code mod that changes these routines away from the words the sites check is not seen at run time: the kernels
  would still answer for them.
- On by default, as the cloth. The in-game check (0 mismatches) and the CPU A/B (−0.95 %) above were run before the
  fix round's bone and rotation-row reads and before the curves' new kernel; both are owed again on the current head.
- The Rust not yet built on a Linux system (its C compiled for Linux, the crate's build checked with Linux's target on
  this PC).
