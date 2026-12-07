# Brief for the session that writes the occlusion stretches' kernel

The complete prompt for the implementer, from `run\briefs\implementer.md`.

---

Write `vis_occloops.c`, the host kernel for **two stretches of the per-model visibility job** (the loop that tests a
part's boxes against the view and the occlusion grids and records the visible runs, and the set-up of the job's 33
frame records), from the specification in this folder. Time box: two hours; at the end of it, stop and report where
you are.

**You may read only these files, all in your working folder:** `SPEC.md`, `INTERFACE.md`, `HARNESS.md`,
`vis_occloops.h` and `vis_occ_arm.h`. Do not open, list or search anything outside this folder: no other folder on
this PC, no repository, no notes, no game files, no earlier kernel, no web. Do not open `run_check.py` or what it
runs; only run it. Your only feedback is its output: pass or fail, and for a mismatch the case's inputs, the expected
bytes and yours.

Write the file in this folder, in your own structure and names, implementing the interface in `vis_occloops.h` exactly
as `INTERFACE.md` describes. Follow `SPEC.md`'s formulas and its order of float operations exactly: the results must be
bit-identical, including the declines. Where the spec computes several lanes together, you may compute them together
with SSE or AVX2 vectors (the file is built for x86-64-v3 and for plain x86-64, and must be exact in both; SSE2 always,
AVX2 and FMA3 behind `__AVX2__` and `__FMA__`); keep `-ffp-contract=off` semantics (no fused multiply-add unless the
spec says the step is fused).

**Speed is a requirement, not a bonus:** at or under the reference's time on `--bench` (HARNESS.md, "Speed": the box
loop's hook and the frame records' hook, ns a call; the bench is noisy when the PC is busy, so compare medians run
against run), within noise. If one stays slower, say which part and why.

Check with:

    python run_check.py vis_occloops.c
    python run_check.py vis_occloops.c --bench --no-exact

(`python` here is whatever Python is on your PATH; `run_check.py` finds the right one itself. Each run writes
`check.log` in this folder. `--seeds 11 --cases 2000` makes a quick round while you work.)

**Done means:** `OVERALL: PASS` at the default size (four seeds of 20,000 cases a stretch, FPCR 0 and FZ, both builds,
the data at the game's high addresses), the lines `declines of plain cases the routine finishes in the stretch` showing
nothing but `value` (under FZ) for every seed, and the bench at or under the targets.

**Report** (your last message, at most 300 words): done or not; the check's summary line and the answered/declined
counts; the bench against the targets; the kernel's line count; the time taken; anything in the spec you found
ambiguous, quoted, with what you assumed.
