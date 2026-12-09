# Brief for the session that wrote the curve kernel

The complete prompt the implementing run received (its kernel is `game/crates/animation/kernels/anim_curves.c`, written
on 2026-12-08 from the kit revised for speed: README.md, "How the kernels were made"). The kit's `SPEC.md`,
`INTERFACE.md` and the kernel's header are this folder's `SPEC.md`, `INTERFACE.md` and the crate's
`kernels/anim_curves.h`; the check and its harness need the game and are not in the repository. The brief of the
kernel it replaced is `BRIEF-2026-12-05.md`.

---

Write `anim_curves.c` in `C:\Longshot\OoT-Native\agent-runs\speed\anim-b\`. Implement
`anim_bone_curves` for every curve of a bone at a frame. The interface returns a private plan of the result
and cache writes. Use your own structure and names. The time box is 45 minutes.

Your sources are `SPEC.md`, `INTERFACE.md` and `anim_curves.h` in this kit. Read only those files, your own
candidate, and the check's terminal output. Invoke the check as a black box. Its source, work folder, earlier
kernels, repository history, game image and translated code are outside the clean room.

The caller supplies round-to-nearest arithmetic with flushing matched to the call. Host MXCSR is `0x1F80`
with guest FZ clear and `0x9FC0` with FZ set. Use plain host SSE arithmetic where it gives the specified
bits. You may compute a private plan and check its results once at the end. A NaN produced or propagated
into any curve or cache float output permits a decline of the whole call. Return zero and leave guest memory
untouched. On any answer, every byte, NaN sign and payload, and guest float status must be exact. Preserve
the specified rounding points, reads, overlap checks and conversion bounds.

**Speed requirement.** The kernel alone must take at most 75% of the time of main's lift at `0ffba5481`
on the same plain calls, leaving room for the production hook. The measured lift was 202.37 ns per call,
or about 151.78 ns for the kernel at 75%. The check measures both again and grades their medians in the
same run. Aim for half the lift's time or less as a stretch goal.

From your run folder in PowerShell, use the following commands. The check keeps its generated work in
`C:\Longshot\OoT-Native\agent-runs\speed\anim-b\work\`.

```powershell
$py = 'C:\Repos\OoT-Modding\venv\Scripts\python.exe'
$check = 'C:\Repos\OoT-Native\work\spec\animation\anim-b\check.py'
& $py -I $check .\anim_curves.c --cases 2000 --seeds 11
& $py -I $check .\anim_curves.c --bench
```

Done means the full four-seed, four-build check and the paired benchmark report `OVERALL: PASS`. Both
v3 builds must answer every required plain case. Builds without FMA must decline every call. Report
answers, declines, plain declines, mismatches, paired ns per call, the 75% limit and elapsed time.
