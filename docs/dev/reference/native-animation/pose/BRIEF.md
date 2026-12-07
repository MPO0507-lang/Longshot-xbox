# Brief for the session that writes the pose kernels

The complete prompt for the implementer, from `run\briefs\implementer.md`.

---

Write `anim_pose.c`, the host kernels for **two pieces of the game's bone-modifier routine** (the sum of a list of
curve drivers, with the fill of a bone's three angle inputs; and the scan that marks the bones below a changed bone),
from the specification in this folder. Time box: two hours; at the end of it, stop and report where you are.

**You may read only these files, all in your working folder:** `SPEC.md`, `INTERFACE.md`, `HARNESS.md`,
`anim_pose.h` and `pose_libm.h`. Do not open, list or search anything outside this folder: no other folder on this
PC, no repository, no notes, no game files, no earlier kernel, no web. Do not open `run_check.py` or what it runs;
only run it. Your only feedback is its output: pass or fail, and for a mismatch the case's inputs, the expected bytes
and yours.

Write the file in this folder, in your own structure and names, implementing the interface in `anim_pose.h` exactly
as `INTERFACE.md` describes: the two functions `anim_pose_driver_sum` and `anim_pose_descendant_scan`, in the one
file. Follow `SPEC.md`'s formulas and its order of float operations exactly: the results must be bit-identical,
including the declines. The file is built for x86-64-v3 and for plain x86-64 and must be exact in both (SSE2 always;
AVX2 and FMA3 behind the compiler's `__AVX2__` and `__FMA__`); keep `-ffp-contract=off` semantics: a fused
multiply-add exactly where the spec writes `fma`, nowhere else. The plain build has no fused multiply-add: there the
sum declines (`POSE_BUILD`) as the end of SPEC.md section 3 says.

**Speed is a requirement, not a bonus.** On `--bench`, within noise: the scan at or under **180 ns** a call;
the sum with every input cached at or under **150 ns** a call; the sum with a fill at or under
**500 ns** a call. HARNESS.md section 3 says where a kernel's time goes and what the read rule lets you do
about it (whole records in one request). If one stays slower, say which part and why.

Check with:

    python run_check.py anim_pose.c
    python run_check.py anim_pose.c --bench

(`python` here is whatever Python is on your PATH; `run_check.py` finds the right one itself. Each run writes
`check.log` in this folder. `--seeds 11 --cases 2000` makes a quick round while you work.)

**Done means:** `OVERALL: PASS` at the default size (four seeds of 20,000 cases a routine, FPCR 0 and FZ, both
builds, the data at the game's high addresses), and the bench at or under the targets.

**Report** (your last message, at most 300 words): done or not; the check's summary lines and the answered/declined
counts; the bench against the targets; the kernel's line count; the time taken; anything in the spec you found
ambiguous, quoted, with what you assumed.
