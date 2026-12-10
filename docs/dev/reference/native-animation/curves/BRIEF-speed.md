# Briefs for the sessions that sped up the curve kernel

Two runs sped up the kernel `BRIEF.md`'s run wrote, one after the other. The first (`2026-12-09_115149_codex_bench-curves-sol`,
Codex with gpt-6.2-sol) received the prompt below without its "History" paragraph, its own folders in place of the
second's, and the starting point "ours 119.23 ns a call, main's 200.09 ns (measured on core 6 of a quiet PC)". The
second received the prompt below, with the first run's report; the file it left is the crate's
`game/crates/animation/kernels/anim_curves.c`. Local folders are named neutrally.

---

You are optimizing one existing, exact C kernel for speed. This is rote optimization: the kernel already exists and is
correct; you don't need to understand the wider project or rewrite anything from scratch. Spend your effort on making
the code faster.

Files:
- Your kernel (edit only this): <run folder>\anim_curves.c
- What it must compute and its contract: <kit>\SPEC.md, <kit>\INTERFACE.md and the header <kit>\anim_curves.h
- How the check and the bench work and how to read their output, if you want it: <kit>\HARNESS.md
Read nothing else in <kit> and nothing else in the repository.

Licensing, in short. The kernel goes into an open-source project that does not take code derived from the game's own
code, so it has to stay what it is now: written from SPEC.md. Three rules follow, and your file reads and your final
kernel are audited against them after the run:
1. Don't open what the check uses or builds: check.py, speed.py, the other .c files in <kit>, and anything under
   <check work folder>. That folder holds a machine translation of the game's routine; a kernel written after reading it cannot
   be used. For the same reason don't disassemble the executables or objects the check builds. "Don't open" includes
   listing that folder and writing into it: only check.py uses it. Debug output of your own goes to your own folder.
2. Don't put the game's data into the kernel: no tables or constants taken from the check's output or its case files.
   Constants that SPEC.md states are fine.
3. Everything the check prints is yours to use: for a mismatch it shows the case's inputs, the expected values and
   yours, and the bench shows the timings.

History: this kernel has already been through one optimization pass by another agent, which took it from the
119.23 ns it started at to where it is now. That agent's report (what it tried, what it kept and what it dropped,
with timings on its own core) is `<run folder>\previous-report.md`: read it, so you don't repeat its experiments. Its
experiment files are not provided.

Check and time it (PowerShell):
  $env:BENCH_CORE = '16'
  $py = '<python>'
  & $py -I <kit>\check.py <run folder>\anim_curves.c --work <check work folder> --seeds 11 --cases 2000      # exactness, quick
  & $py -I <kit>\check.py <run folder>\anim_curves.c --work <check work folder> --bench --no-exact            # speed alone
The check must show 0 mismatches and 0 plain declines; a faster version that fails doesn't count. The bench compares
your kernel with main's own compiled routine ("main ns/call" and "kernel ns/call", medians of alternating rounds). Its
"75% limit" / "SLOWER" / "OVERALL: FAIL" speed verdict and its exit code 1 for speed are obsolete: ignore them and
compare the kernel's ns/call with main's. The bench exits non-zero for a real failure too (a declined or wrong timing
case): read its last lines.

Starting point: ours 112.95 ns a call, main's 201.05 ns (the previous agent's own measurement, on core 16 of this PC while other agents were working). Your core (16) may read a
little differently, and other agents are compiling and timing on other cores of this PC while you work, so a single
run can be off by a few percent: time the starting kernel yourself first, and repeat a bench before you keep or drop a
small gain. Compare kernel against main within one run, not across runs.

Make it as fast as you can. There's no target and no time limit: keep going while you have ideas that might help. Keep
your best exact version as the file (save experiments under other names in the same folder).

When you're done, run the full check once (the first command without --seeds/--cases) and the bench, and report:
1. ours / main / multiplier before and after
2. the full check's mismatches and plain declines
3. each idea: ns before -> after, kept or not
4. what you'd try next
