# Speed brief for the glue loops

Write and optimise `glue_loops.c` in your assigned working folder. Implement the item walk and both modes of the
pair loop. Follow the published byte, read, and answer contracts, including the MXCSR entry state with every sticky
flag combination in both FZ modes.

Your reference files are `SPEC.md`, `INTERFACE.md`, and `glue_loops.h`. Read those files and your own candidate.
Use the check's output for feedback. Run the commands below without opening the harness, its inputs, or any
earlier implementation.

```powershell
python -I check.py glue_loops.c --work scratch/glueloops-speed --show 0
python -I check.py glue_loops.c --work scratch/glueloops-speed --bench
```

Starting medians in ns/call, core 6. Main is the loop cut compiled from `0ffba5481` IR verified against the pinned
build manifest. The starting kernel passed the full exact check with zero plain declines.

| Loop | Build | Main | Starting kernel |
|---|---|---:|---:|
| Item walk | x86-64-v3 | 500.40 | 991.65 |
| Pair loop | x86-64-v3 | 2,857.95 | 4,880.35 |
| Item walk | x86-64 | 505.00 | 1,016.40 |
| Pair loop | x86-64 | 2,845.00 | 5,065.16 |

Require `OVERALL: PASS` and zero plain declines for the exact check. Report the exact check summary and your final
paired medians and main/kernel ratios for both loops and both builds.
