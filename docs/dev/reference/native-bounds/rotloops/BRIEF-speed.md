# Speed brief for the bounds rotation kernel

Write `bounds_rotloops.c` for one object's bounding-sphere stretch. Implement the interface and match the
required results and declines exactly. Keep the x86-64 and x86-64-v3 builds working. The incoming MXCSR
sticky flags can have any combination at either setting of FZ.

Read only `SPEC.md`, `INTERFACE.md`, `bounds_rotloops.h`, your own candidate, and the output of the two commands
below. Run `check.py` as a black box. Keep your candidate and check work under `the local scratch folder`.

From your scratch folder, use these commands in PowerShell.

```powershell
$python = 'python'
$check = 'check.py'
& $python -I $check .\bounds_rotloops.c --work .\check-work
& $python -I $check .\bounds_rotloops.c --work .\check-work --bench
```

Use `--seeds 11 --cases 2000` on the exactness command while iterating. Run the default exactness corpus before
reporting the result. Report its comparison count and mismatches, both benchmark medians and their ratio, and
any blocker. The benchmark compares the direct kernel call, including its views, with the pinned `0ffba5481`
lift cut at the stretch boundaries. The cut includes the state transfers at those boundaries.

The current kernel passed all 641,056 comparisons under the new entry contract. Starting medians on a Ryzen
9 5900X (2,000 plain calls, 51 rounds, logical CPU 6) were **90.18 ns/call** for the pinned lift cut and
**36.28 ns/call** for the current kernel, a main/kernel ratio of **2.486×**.
