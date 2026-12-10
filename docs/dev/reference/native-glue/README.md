# Native physics glue

`HOS_NATIVE_GLUE` would control the geometry entries the [geometry kit](leaves/SPEC.md) specifies: the box transform,
the two matrix-to-quaternion entries (one kernel) and the point transform. **None is wired since `main`'s #2235**
(`main` @ `fe0f4577d`), whose lifted float code got faster than each kernel. In ns a call, the kernel alone against
`main` @ `fe0f4577d`'s lift, offline bench:

- box transform: slower (48.07 against 33.21), left unwired;
- primary matrix-to-quaternion entry: slower (16.35, and about 7 for the float-control guard it needs, against 18.32),
  left unwired;
- second matrix-to-quaternion entry: slower (16.90, and about 7 for the float-control guard it needs, against 19.23),
  left unwired;
- point transform: slower (18.08 against 3.54), left unwired.

The quaternion kernel alone is faster than the lift; a hook must enter it at the float control its proof had
(`native_hook::fp::at_default`, about 7 ns a call), and with that it is slower. Their site rows are removed and the
crate installs nothing; the kernels, the hooks and their tests remain for offline work and a later wiring.

The world's pair loop and item walk remain available for offline tests (the [loops kit](loops/SPEC.md)).

## Provenance

Grok session `01a24852-2833-7471-acf7-be5f185fc29f` wrote the current leaves kernel in a fresh clean-room run.
It received the geometry kit and pass/fail feedback under the [implementer's brief](leaves/BRIEF.md).
An independent exactness gate passed all four configurations. The port wires the kernel through the ABI
of the pinned build. That gate runs against the game's routine in an Arm emulator and stays outside this
repository; `game/tests/glue/` holds what can be checked without the game: the interface on
random calls (every in-class call done, a declined call writing nothing) and the same bytes from the
kernel built for this CPU, x86-64-v2, baseline x86-64 and at `-O0`.

The December exactness gate covered the FZ boundary where the lift rounds a result to a normal value and the
guest CPU flushes it to zero. The kernel declines that case.

A separate Opus session wrote the [damping kit](damping/SPEC.md). Grok session
`01a248b6-793a-7160-8b49-d1a97b408327` wrote the current kernel from the amended kit and pass/fail feedback.
The fresh clean-room kernel replaces the amendment-pass source through the same
[interface](damping/INTERFACE.md). An independent exactness gate passed all 16 configurations.

The [loops kit](loops/SPEC.md) (the item walk and the pair loop of `f_806b0e80`) was written by a Claude Opus 5.5
session (a Claude Code subagent of the run's main session) from the game's routine; a separate clean Claude Opus 5.5
session reviewed the spec, and its findings were answered in the spec before the kernel was written. The kernel
(`game/crates/glue/kernels/glue_loops.c`) was written by Claude Opus 5.5 headless session
`694cf399-bc95-4ece-9d24-3ad3ccccdf5b`, which saw only `SPEC.md`, `INTERFACE.md`, the check's own description and the
header, and the check's pass / fail output, under the [implementer's brief](loops/BRIEF.md); it goes in as that
session wrote it. Its exact gate (the game's routine in an Arm emulator on the developer's dump, both loops, four
seeds of 20,000 cases, FPCR 0 and flush to zero, the data at 64 GB and just below 2^39, x86-64-v3 and plain x86-64,
only the pages the routine touches present) passed with 0 mismatches, and three deliberately broken kernels failed it.
The check and its cases stay outside this repository.

## The pair loop

The routine files the world's bodies for the frame. Its pair loop visits each element of the world's element list (a
pair of bodies) and, for each lane of the eight, files the pair of the two bodies' lane records in the world's pair
list when both are active. It has two heads, one where a lane count gives the lanes and one where eight lane masks
give them; each is a `jump` site at the head (`glue.pairs`, `glue.pairsOther`), and the kernel answers for the rest of
the loop from the element the loop is at. What the hooks hand back, check mode and the counts:
`game/crates/glue/README.md`, "The pair loop".

**Left unwired** (production-hook timing, 2026-12-07): `glue.pairs` slower (3,240.62 against 1,254.73 ns a pass),
`glue.pairsOther` slower (3,510.66 against 1,177.49 ns a pass); no site rows, nothing installed, the hooks kept.

**The hooks against the game's routine** (2026-12-07). The crate's own callbacks on the stand-in host against the
routine in an Arm emulator on the developer's dump, on the kit's cases: seeds 11 and 31, 20,000 cases each at 64 GB
and just below 2^39, FPCR 0 and flush to zero, 160,000 cases (59 left out, whose routine touches a page outside the
case's data: the stand-in's window is that data alone). On the plain path, 0 mismatches: 125,054 calls answered whole,
9,041 in part and 25,846 declined (the stop and count kinds); a done answer leaves every register as given and stores
exactly the routine's bytes, every stored page marked; after a part answer or a decline the routine run on from the
head ends as the routine does, and every ordinary case the routine completes is answered whole. In check mode, the
head stores nothing and changes no register; the way out compared 125,054 predictions with the routine's end state, 0
mismatches, and reported all 5,001 differences planted in what the routine left (a stored byte, a bit of x19 to x29
or SP, an FPSR flag). Game-free, the crate's tests plant broken kernels (a dropped store, a stray store) that check
mode reports, and a refused second list that puts back the first.

The item walk's kernel is exact but slower than main's lift (535 against 510 ns a pass), so it is left unwired: its
adapter stays buildable and tested, with no site row.

## What the hooks preserve

Each geometry hook replaces a whole function. Its one destination is the complete result, 16 bytes for
the quaternion entry and 32 for the box. These are void routines with no guest stack frame or
stack residue. The native path leaves the registers and FPSR as given. The hook passes FZ from FPCR and the
lift's cumulative-status policy is explained in the [interface](leaves/INTERFACE.md).

Check mode snapshots the destination specified by the call, predicts the kernel's answer in scratch, and
compares the bytes and caller-visible registers after the lift runs. An empty box can read its bounds between
stores. When its input and output overlap, the scratch preserves that overlap. The lift's result remains in the game.

**Reads.** On a call it answers, a hook reads guest memory only on pages the game's routine also reads on that call
(or in the game image, which is always committed): it cannot commit memory or fault where the routine would not, and
its writes match the routine's byte for byte. The geometry hooks also read no byte their routine skips: a read audit of
the re-proof (2026-12-06, the routine's read trace in Unicorn on every answered call, two seeds, two placements, FZ off
and on) found none for the box transform and the primary quaternion entry, nor for the unwired copy and point
transform. Check mode copies destinations with a guarded copy that fails instead of faulting.

The pinned image has 20 direct box call sites, 34 at the primary quaternion entry and 15 at its copy, and
49 point call sites. The callers use the output buffers and their own preserved state. The number of dynamic
calls depends on the scene. Each entry can be timed independently.

## Cloth damping

Damping is off and has no site rows. The stack-residue probe reached `f_804e3b00`, which
copies a struct with one unwritten padding byte into its result. The probe used a hypothesized caller chain.
Whether that copy can reach the skipped power calls' spill bytes at the same depth during play remains unresolved.
The damping kernel and hooks stay buildable for offline tests while the lift runs the loop.

The game runs the two power calls for the first weighted particle of each run. The damping hook takes their
results and processes a prefix whose power arguments repeat. The translated step advances the four record
pointers and the particle count when the hook hands back control. A changed power argument returns the next
particle to the lift, including its power calls. The kernel declines at the FZ rounding boundary or stops the
prefix before a later particle reaches it.

The offline tests drive the check-mode observers directly. The loop step checks the predicted continuation
registers, and the loop exit compares every byte of the predicted velocity records, the frame and the state
the epilogue still uses. The offline callback proof executed the jump and verified
the actual hand-back used by the continuation. An in-game check passes when both mismatch and unpaired
prediction counts are zero.

Check mode's own offline proof (2026-12-06, this branch's hooks with the damping rows put back, the observers called
on the game's loop in an Arm emulator at the site, the step and the way out; seeds 11 and 31, at 64 GB and just below
2^39, FZ off and on): 40,000 clean cases, 57,454 predictions compared, 0 mismatches and 0 unpaired, the guest state
left as it was at every call. Faults planted in the prediction after the kernel ran each showed in all eight
configurations: a wrong bit in each lane of the first record and in the prefix's last record, a missing record write
and a stray write inside the answered prefix (every planted prediction a mismatch); a wrong value in each continuation
register (the four record pointers and the restored anchor: every one a mismatch; the count: each a mismatch or an
unpaired prediction); a raised FPSR flag. A stray write past the answered prefix shows only when a later prediction
covers that record (286 of 2,488 planted), since the check compares the prefix each prediction answers; the
hook-level proof checks that an answered call writes nothing outside it.

For a future wiring trial, measure damping from outside the whole function, since a single loop can reach
the hook again. Compare `HOS_NATIVE_GLUE=0` against pinned main to account for the cost of the trial's
dormant sites.

The skipped power calls use scratch below the damping frame. The next power call initializes its own spills
before reading them. The loop reads its current frame and the caller resumes in its own frame. The kernel
declines when an array or its settings span overlaps the damping frame or the reserved scratch below it.

## ExeFS patches

The builder protects sites, jump targets, guards, and signatures. A patch elsewhere in a replaced routine
can apply, so a leaf answers only while the build's patch ranges (in the game module) say no patch writes a byte of its
routine (`game/crates/native-hook/README.md`, "Patched code runs translated"). A patched routine, or a build
with no ranges, runs translated on every call, counted as declined ("patched or unknown code").
`HOS_NATIVE_GLUE=0` runs the translated code for every call.

## Pair loop speed round

The Sol kit pass, Codex session `01a25db2-3772-7301-93dd-55823174d4f9`, revised the
[interface](loops/INTERFACE.md) for the game's FZ entry and all incoming sticky flag masks.
Claude Fable 5.2 wrote the replacement from the kit and [speed brief](loops/BRIEF-speed.md).
The implementer session ID is not recorded. The exact gate passed 16/16 for the replacement.
