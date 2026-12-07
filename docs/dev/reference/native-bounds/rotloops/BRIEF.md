# Brief for the session that writes the bounding-sphere kernel

The complete prompt the implementer was given: the run's implementer brief, filled in for this kit.

---

Write `bounds_rotloops.c`, the host kernel for **the object's bounding sphere** (one object's pass of the game's bounds
update: from an entity's box, position and scale and a few settings, the centre and radius of its bounding sphere and
the reach values the visibility tests after it use; it answers or declines the pass whole), from the specification in
this folder. Time box: two hours; at the end of it, stop and report where you are.

**You may read only these files, all in your working folder:** `SPEC.md`, `INTERFACE.md`, `HARNESS.md` and
`bounds_rotloops.h`. Do not open, list or search anything outside this folder: no other folder on this PC, no
repository, no notes, no game files, no earlier kernel, no web. Do not open `run_check.py` or what it runs; only run it.
Your only feedback is its output: pass or fail, and for a mismatch the case's inputs, the expected values and yours.

Write the file in this folder, in your own structure and names, implementing the interface in `bounds_rotloops.h`
exactly as `INTERFACE.md` describes. Follow `SPEC.md`'s formulas and its order of float operations exactly: the results
must be bit-identical, including the declines. Where the spec computes several values together, you may compute them
together with SSE or AVX2 vectors (the file is built for x86-64-v3 and for plain x86-64 and must be exact in both: SSE2
always, FMA3 and AVX2 behind `__FMA__` and `__AVX2__`); keep `-ffp-contract=off` semantics (no fused multiply-add unless
the spec says the result is fused).

**Speed is a requirement, not a bonus:** at or under **45 ns** a pass on `--bench`, within noise (main's lift of the
pass takes about 120 ns there, and the production hook adds about 40 to 80 ns around a kernel). The bench times the
kernel through the hook's bridge, views included: few views, and simple ones, matter. If it stays slower, say which
part and why.

Check with:

    python run_check.py bounds_rotloops.c
    python run_check.py bounds_rotloops.c --bench

(`python` here is whatever Python is on your PATH; `run_check.py` finds the right one itself. Each run writes
`check.log` in this folder. `--seeds 11 --cases 2000` makes a quick round while you work.)

**Done means:** `OVERALL: PASS` at the default size (four seeds of 20,000 cases, FPCR 0 and FZ, both builds, the data at
the game's high addresses), and the bench at or under the target.

**Report** (your last message, at most 300 words): done or not; the check's summary line and the answered/declined
counts; the bench against the target; the kernel's line count; the time taken; anything in the spec you found
ambiguous, quoted, with what you assumed.
