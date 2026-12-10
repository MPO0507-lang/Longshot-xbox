# Speed brief for the actor distance walk

Write and tune `spatial_walk.c` in your working folder from the behavioural specification. Preserve every
observable result and the read-page rule across both builds, both FZ modes and all incoming MXCSR flag masks.

Read `SPEC.md`, `INTERFACE.md`, `spatial_walk.h` and `spatial_arm.h`. Use the output of the two commands below
as feedback. The harness, previous kernels, Longshot source and the game files are outside this brief.

Run both commands from the folder containing your `spatial_walk.c`, with `KIT_DIR` and `SCRATCH` pointing
to the local offline kit and scratch directory.

```powershell
python -I "$env:KIT_DIR/check.py" ./spatial_walk.c --work "$env:SCRATCH/optimise-exact"
python -I "$env:KIT_DIR/check.py" ./spatial_walk.c --work "$env:SCRATCH/optimise-bench" --bench --no-exact
```

Starting medians on core 6 over 2,000 plain calls were **141.98 ns/call** for main at `0ffba5481` and
**191.08 ns/call** for the current kernel (`main/kernel` **0.743×**). The current kernel passed all
640,512 exactness comparisons, covering all 64 incoming masks in each FZ mode on each build.

Report the full exactness verdict, answer and decline counts by build, paired medians in ns/call, and
`main/kernel` from the same benchmark run. Identify any mismatch or bench decline that still needs work.
