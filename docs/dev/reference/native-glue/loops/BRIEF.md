# Brief for the session that writes the glue loops kernel

The complete prompt for the implementer, from `run\briefs\implementer.md`.

---

Write `glue_loops.c`, the host kernel for **the two filing loops of the physics glue** (the item walk, which gives
active records a new item and files their pairs, and the pair loop, which files the pairs of two bodies' active lane
records), from the specification in this folder. Time box: two hours; at the end of it, stop and report where you are.

**You may read only these files, all in your working folder:** `SPEC.md`, `INTERFACE.md`, `HARNESS.md` and
`glue_loops.h`. Do not open, list or search anything outside this folder: no other folder on this PC, no repository,
no notes, no game files, no earlier kernel, no web. Do not open `run_check.py` or what it runs; only run it. Your only
feedback is its output: pass or fail, and for a mismatch the case's inputs, the expected bytes and yours.

Write the file in this folder, in your own structure and names, implementing the interface in `glue_loops.h` exactly as
`INTERFACE.md` describes. Follow `SPEC.md`'s order of reads and stores exactly: the results must be byte-identical,
including the bytes the loops store, the answers and the stops. The loops do no float arithmetic; the file is built for
x86-64-v3 and for plain x86-64 and must be exact in both.

**Speed is a requirement, not a bonus:** at or under **450 ns** a call for the item walk and **3,060 ns** for the pair
loop on `--bench` (x86-64-v3), within noise. Those are the game's own translated loops on the same calls less about
60 ns for the hook: a kernel slower than that costs the game time instead of saving it. The loops are integer
pointer-chasing (HARNESS.md, "Speed"): the time is won by doing less work a step, not by vectors. If it stays slower,
say which part and why.

Check with:

    python run_check.py glue_loops.c
    python run_check.py glue_loops.c --bench

(`python` here is whatever Python is on your PATH; `run_check.py` finds the right one itself. Each run writes
`check.log` in this folder.)

**Done means:** `OVERALL: PASS` at the default size (four seeds of 20,000 cases, FPCR 0 and FZ, every build variant, the
data at the game's high addresses), and the bench at or under the target.

**Report** (your last message, at most 300 words): done or not; the check's summary line and the answered/declined
counts; the bench against the target; the kernel's line count; the time taken; anything in the spec you found
ambiguous, quoted, with what you assumed.
