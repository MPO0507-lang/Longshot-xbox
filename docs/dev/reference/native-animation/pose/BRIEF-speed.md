# Optimise the pose kernels

Write `anim_pose.c` in your working folder for the driver-list sum and descendant scan. Implement both entries
from `anim_pose.h` using `SPEC.md` and `INTERFACE.md`, including the required FZ declines and the entry contract
for every incoming sticky mask. Keep both x86-64-v3 and plain x86-64 exact.

You may read `SPEC.md`, `INTERFACE.md`, `anim_pose.h`, `pose_libm.h`, your own candidate and the check output.
Run `run_check.py` without opening it or its dependencies. Use only these inputs and your own work. Earlier
kernels, the game and its disassembly, implementation notes, Longshot and its worktrees are outside this run.

```text
python run_check.py anim_pose.c
python run_check.py anim_pose.c --bench
```

The starting run found 2,664 required FZ boundary declines that the x86-64-v3 sum answered. The scan had zero
mismatches. The check exercises 128 FZ and sticky combinations per routine and build. Finish with zero
mismatches and report the medians for all three bench groups.

| Plain calls | Starting kernel median, ns/call |
|---|---:|
| Cached sum | 182.47 |
| Sum with a cache fill | 732.58 |
| Descendant scan | 245.21 |

These are direct calls on core 6. Pinned main `0ffba5481` has no callable boundaries for the two stretches,
so the bench cannot print a main number or a ratio. The earlier production-hook measurement for the retained
sum site was 457.52 ns/call lifted and 445.21 ns/call through the hook with the kernel.
