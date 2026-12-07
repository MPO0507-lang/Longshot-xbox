# Brief of the session that wrote the kernel

The complete prompt the kernel's writer received (2026-12-07). It was given only the kit (`SPEC.md`, `INTERFACE.md`,
`HARNESS.md`, the header) and the check's output.

---

## Claude Opus 5.5 headless session `f328f5c3-4767-4849-a04c-7f7376b3e42e`

Write `physics_epasetup.c`, the host kernel for **the EPA plane set-up (the collision solver's step that builds the new faces of its expanding polytope and computes each face's plane)**, from the specification in this folder. Time box: two hours; at the end of it, stop and report where you are.

**You may read only these files, all in your working folder:** `SPEC.md`, `INTERFACE.md`, `HARNESS.md` and `physics_epasetup.h`. Do not open, list or search anything outside this folder: no other folder on this PC, no repository, no notes, no game files, no earlier kernel, no web. Do not open `run_check.py` or what it runs; only run it. Your only feedback is its output: pass or fail, and for a mismatch the case's inputs, the expected bytes and yours.

Write the file in this folder, in your own structure and names, implementing the interface in `physics_epasetup.h` exactly as `INTERFACE.md` describes. Follow `SPEC.md`'s formulas and its order of float operations exactly: the results must be bit-identical, including the float status bits and the declines; the flush-to-zero decline of SPEC.md section 6 is required, and every call in INTERFACE.md's "Which calls must be answered" must be answered. The kernel never writes guest memory and reads only where the routine reads (INTERFACE.md, "Reads"). Where the spec computes several lanes together, you may compute them together with SSE or AVX2 vectors (the file is built for x86-64-v3 and for plain x86-64 and must be exact in both: SSE2 always, AVX2 behind `__AVX2__`); keep `-ffp-contract=off` semantics (no fused multiply-add: SPEC.md fuses nothing).

**Speed is a requirement, not a bonus:** at or under 257 ns a call on x86-64-v3 and 269 ns a call on plain x86-64 on `--bench`, within noise. If it stays slower, say which part and why.

Check with:

    python run_check.py physics_epasetup.c
    python run_check.py physics_epasetup.c --bench

(`python` here is whatever Python is on your PATH; `run_check.py` finds the right one itself. Each run writes `check.log` in this folder. `--seeds 11 --cases 2000` makes a quick round while you work.)

**Done means:** `OVERALL: PASS` at the default size (four seeds of 20,000 cases, FPCR 0 and FZ, both builds, the data at both high addresses), the line `declines of calls every candidate must answer: {}`, and the bench at or under the targets.

**Report** (your last message, at most 300 words): done or not; the check's summary line and the answered/declined counts; the bench against the targets; the kernel's line count; the time taken; anything in the spec you found ambiguous, quoted, with what you assumed.
