# Brief for the session that wrote the world matrices kernel

The complete prompt the implementing run received (`2026-12-09_053239_codex_speed-impl-world`: README.md, "How the
kernels were made"), written from the kit revised for speed and the game's entry state. The kernel in the crate,
`game/crates/animation/kernels/anim_world.c`, is that run's file sped up by a second run (`BRIEF-speed.md`). Its working
folder held this folder's `SPEC.md` and `INTERFACE.md`, the kernel's header, the check's `HARNESS.md` and a runner for
the check; the check and its harness need the game and are not in the repository. The brief of the kernel it replaced
is `BRIEF-2026-12-05.md`.

---

Write `anim_world.c`, the host kernel for **the bones' world matrices from their parents** (a skeletal animation
library's pass that turns each bone's local record into its world matrix from its parent's, with the parent's scale
compensated where asked and the bone's own scale applied), from the specification in this folder. Your run folder (the candidate and the check's work folder, `work\`) is
`<run folder>\`. Time box: one hour;
at the end of it, stop and report where you are.

**You may read only these files, all in your working folder:** `SPEC.md`, `INTERFACE.md`, `HARNESS.md` and
`anim_world.h`. Do not open, list or search anything outside this folder: no other folder on this PC, no repository,
no notes, no game files, no earlier kernel, no web. Do not open `run_check.py` or what it runs; only run it. Your only
feedback is its output: pass or fail, and for a mismatch the case's inputs, the expected bytes and yours.

Write the file in this folder, in your own structure and names, implementing the interface in `anim_world.h` exactly
as `INTERFACE.md` describes: the one function `anim_world`. Follow `SPEC.md`'s formulas and its order of float
operations exactly: the results must be bit-identical, including the declines. Where the spec computes several lanes
together, you may compute them together with SSE or AVX2 vectors (the file is built for x86-64-v3 and for plain
x86-64, and must be exact in both; SSE2 always, SSE4.1 / AVX2 / FMA behind `__SSE4_1__` / `__AVX2__` / `__FMA__`); keep
`-ffp-contract=off` semantics (no fused multiply-add unless the spec says the result is fused: SPEC.md 2.1's fused
steps are, and nothing else is).

**The float environment you are entered with** (INTERFACE.md, "The host's float environment" and "NaNs"): the
caller has already set the host's MXCSR to the game's float control for the call (`0x1F80`, or `0x9FC0` with
flush-to-zero and denormals-are-zero when `fz` is 1), with whatever sticky exception flags the thread had (any of the
64 combinations). So plain host SSE / FMA arithmetic already flushes as the call's `fz` says: do not emulate flushing
per operation. Two things it does not give, and both are allowed as declines: the flush boundary class (SPEC.md 0.5,
MUST decline `ANIM_WORLD_NARROW`), and NaNs: a call in which an operation makes or carries a NaN may be declined
(`ANIM_WORLD_NAN`), so you may compute everything with plain arithmetic and test what you computed once at the end.
Every plain call must be answered whatever flags it is entered with; leave the control bits and the incoming flags
as you found them.

**Speed is the requirement:** the kernel alone at **75 % or less of the time of main's lift** of this routine (Longshot
`main` at `0ffba5481`), measured by `--bench`'s paired run on the same 2,000 game-like calls (first bone 1, 20 to 40
bones, FPCR 0 and FZ alternating, two calls in three entered with prior host flags): its line
`=> speed: kernel K ns a call, main's lift M; the 75% limit L; ...: PASS`. When this kit was revised main's lift took
about 475 ns a call, so the limit is about 356 ns. Stretch goal: half of main's time or less. Native code can do
everything the lift does and stay exact; if it stays slower, say which part and why.

Check with:

    python run_check.py anim_world.c
    python run_check.py anim_world.c --bench

(`python` here is whatever Python is on your PATH; `run_check.py` finds the right one itself. Each run writes
`check.log` in this folder. `--seeds 11 --cases 2000` makes a quick round while you work.)

**Done means:** `OVERALL: PASS` at the default size (four seeds of 20,000 cases, FPCR 0 and FZ, both builds, the data
at the game's high addresses), the line `declines of plain cases ... with the gate open: {}` for every seed, no call
of the flush boundary class answered (its line lists declines only), and the bench's `=> speed` line saying PASS.

**Report** (your last message, at most 300 words): done or not; the check's summary line and the answered/declined
counts; the bench against the target; the kernel's line count; the time taken; anything in the spec you found
ambiguous, quoted, with what you assumed.
