# Crowd kernels: the C interface

The shared header, `crowd_kernels.h`, declares three functions. The capsule's and the neighbour's kernels were
rewritten for speed from revisions of this kit (each candidate one file supplying its one function): in this repository
`crowd_capsule.c` and `crowd_agent.c`; the choice loop's is `crowd_kernels.c`.

```c
int crowd_capsule(const CrowdCapsuleCall *call, CrowdOut *o, int *why);     /* SPEC.md section 1 */
int crowd_agent(const CrowdAgentCall *call, CrowdOut *o, int *why);         /* SPEC.md section 2 */
int crowd_choose(const CrowdChooseCall *call, CrowdChooseOut *o, int *why); /* SPEC.md section 3 */
```

Plain C (gnu11), x86-64, SSE2 intrinsics allowed (SSE4.1 / AVX2 behind the compiler's own `__SSE4_1__` / `__AVX2__`),
built with `-std=gnu11 -O2 -ffp-contract=off -fno-strict-aliasing -Wall -Wextra -Werror` for both `-march=x86-64-v3` and
`-march=x86-64`, and exact in both. No C++, no other source files, no build files. It may include `crowd_kernels.h`
and the standard C headers and intrinsics headers.

## Common rules

- **Reads.** `call->range(a, n)` gives the host pointer of guest bytes `[a, a + n)`, or NULL when they are not all
  mapped. Ask for a range only on the path where the routine reads it, in the order SPEC.md gives; asking reads
  nothing and may be repeated. NULL: decline `CROWD_RANGE`. Guest memory is one flat mapping: within a range `range`
  returned, host and guest addresses differ by the same amount.
- **Writes.** A kernel never writes guest memory. It returns the bytes to store in `CrowdOut`, and the caller stores
  them (or, in Longshot's check mode, compares them with what the game's code wrote). Before answering, every region
  it reports written must be accepted by `call->store(a, n)` (non-NULL: all mapped, no byte in the game image); else
  decline `CROWD_STORE`.
- **Float control.** `call->fz` is 1 when the call runs with flush-to-zero on, else 0. The caller calls a kernel only
  when the guest's float control is at its default (round to nearest, no default NaN, no traps) apart from
  flush-to-zero.
- **Float status: none.** Longshot's lift raises none of the Arm's cumulative status flags (IOC, DZC, OFC, UFC, IXC,
  IDC), so a kernel is told every one of them is set already and reports none: there is no status result, and the
  guest's status is left as it was. SPEC.md 0.3 says where the flags an operation would raise still decide a decline.
- **Capsule entry.** The caller saves its host float environment, sets MXCSR to `0x1f80` when `call->fz == 0`
  or `0x9fc0` when it is 1, and restores the saved word after either return. Both settings round to nearest even
  and mask exceptions. The latter sets FTZ and DAZ together. Host SSE arithmetic can use that environment directly.
  SPEC.md section 1 gives the smallest-normal boundary and the result bits that still need care.
- **Capsule NaNs.** A computed or propagated NaN in a lane the routine stores permits a whole-call decline
  (`CROWD_OUT`). Stage the outputs, test them once if desired, and leave all guest bytes untouched on decline.
  The caller runs the translated routine. Every answered NaN must have the game's exact sign, quiet bit and payload.
- **Neighbour entry (2026-12-09).** The caller sets MXCSR's control bits to `0x1f80` when `call->fz == 0` or `0x9fc0`
  when it is 1 (FTZ and DAZ together; round to nearest even, every exception masked), and puts its own word back after
  either return. So host SSE and AVX arithmetic already flushes as the game does for the call, and the kernel need not
  set MXCSR or emulate flushing per operation (SPEC.md 0.4, "The neighbour's float environment", has the one boundary
  that still needs care). **The six exception flags are as the caller's thread had them: any of them may be set on
  entry**, and in the game most calls arrive with some set. A kernel must not decline because of a flag it did not
  raise itself: one that reads the flags has to clear them first and put the entry word back before returning.
- **Neighbour NaNs.** A NaN, computed or carried from an input, in a lane the call stores permits a whole-call decline
  (`CROWD_OUT`): stage the outputs, test them once at the end if desired, write nothing on decline. The caller then
  runs the translated routine. Every answered NaN must have the game's exact sign, quiet bit and payload.
- **Choice entry.** This kernel is entered with the x86 MXCSR at round to nearest, flush-to-zero and
  denormals-are-zero off, all exceptions masked (status flags: anything). If it changes MXCSR it puts it back before
  returning. A file compiled with `#pragma STDC FENV_ACCESS ON`, with MXCSR read and written by volatile asm, keeps the
  compiler from moving or dropping float operations; the signalling ordered compares must be inline asm (SPEC.md 0,
  "Compares").
- **Result.** Return 1 with the output filled and `*why = CROWD_DONE`, or 0 with `*why` set to a reason below: then
  nothing is to be stored, and the caller runs the game's own code. Declines cost speed, not correctness, but a kernel
  that declines ordinary calls does not do its job (the kit's HARNESS.md gives the share the reference answers).
- **Threads.** The game runs these routines on several worker threads: no writable globals shared between calls.

| Reason | When |
|---|---|
| `CROWD_RANGE` | a range the routine reads is not mapped |
| `CROWD_STORE` | a region the call writes is not mapped, or lies (in part) in the game image |
| `CROWD_ALIAS` | two ranges overlap where SPEC.md 0.4 forbids it (the routine's own stack frame, tables read while stored) |
| `CROWD_POINT` | (capsule) a zero-length capsule |
| `CROWD_VALUE` | a value outside the class SPEC.md allows: a tiny product or quotient, a tiny float read under flush-to-zero, a subnormal operand or tiny inexact result (0.4); Arm's maximum of a NaN; a NaN read by the choice loop, or its product or quotient of exactly `2^-126` (3.5) |
| `CROWD_OUT` | a lane to be stored would be a NaN or a subnormal |
| `CROWD_ORDER` | a scalar comparison meets a NaN or a subnormal |
| `CROWD_MONITOR` | (choice) the thread's Havok monitor is absent or recording |

## The two whole routines: `crowd_capsule` and `crowd_agent`

Each answers one whole call of its routine or declines it whole. The arguments, by meaning (all guest addresses but
`fz`; layouts in SPEC.md sections 1 and 2):

| `CrowdCapsuleCall` | Meaning |
|---|---|
| `position` | the character's position |
| `end1`, `end2` | the capsule's two ends |
| `radius` | the radius pair |
| `push` | the push pair |
| `block` | the candidate block |
| `table_cell` | the cell holding the score table's address |
| `stack` | the stack address at entry: the 8-byte word at it holds the accumulator's address; the routine's own frame is the 0x90 bytes below it (SPEC.md 0.4, "Memory") |
| `fz`, `range`, `store` | as above |

| `CrowdAgentCall` | Meaning |
|---|---|
| `self`, `other` | the character and its neighbour |
| `normal` | the plane's normal |
| `block` | the candidate block |
| `pair` | the pair G |
| `push` | the push pair K |
| `table_cell`, `pen_cell` | the cells holding the score table's and the penalty table's addresses |
| `stack` | the stack address at entry: the word at it holds the accumulator's address; the routine's own frame is the 0x10 bytes below it |
| `fz`, `range`, `store` | as above |

What a done call leaves, `CrowdOut`: everything a caller can see after the routine returns.

| Field | Meaning |
|---|---|
| `result` | the routine's return value, 0 or 1 |
| `acc_written`, `acc_at`, `acc` | the accumulator (16 bytes: 4 floats) and its guest address, when the call writes it |
| `pen_written`, `pen_at`, `pen` | (neighbour) the penalty table (512 bytes) and its address, when written |
| `table_written`, `table_at`, `table` | the score table (512 bytes) and its address, when written |

The caller stores the regions flagged written, in this order: accumulator, penalty table, score table, and sets the
return value. Nothing else: the routines' other effects (their own stack frame below `stack`, scratch registers,
condition flags) are dead when they return, so a kernel computes none of them.

## The choice loop: `crowd_choose`

The kernel answers the scoring loop of the choice routine, from its first entry to its way out, or declines it whole
(the caller then lets the game's loop run). `CrowdChooseCall` carries the loop's inputs by meaning (SPEC.md 3.1); each
float is passed as its binary32 bits, each row as lanes 0 to 3:

| Field | Meaning |
|---|---|
| `times`, `pen` | guest addresses of the time-to-impact table and the penalty table (32 groups of 4 floats each) |
| `bytes_base` | the candidates' byte block: group `g + 1`'s 8 bytes at `bytes_base + 8 + 8 g` |
| `monitor_cell` | guest address of the 8-byte cell holding the thread's Havok monitor (SPEC.md 3.2: 8-byte addresses, one flag byte) |
| `desire_u`, `desire_w`, `scale` | the desired-u, desired-w and scale pairs (2 floats each) |
| `cand_u`, `cand_w` | group 0's candidates, decoded |
| `offset`, `step` | the decoding rows OFFSET and STEP, four lanes each, used lane by lane (not the broadcast step pair of the whole routines) |
| `threshold`, `reach`, `bias`, `shape`, `gain` | THRESHOLD, REACH, BIAS, SHAPE, GAIN |
| `axis_u`, `axis_w`, `side_u`, `side_w`, `k_u`, `k_w`, `w_far`, `w_near` | AXIS_U, AXIS_W, SIDE_U, SIDE_W, K_U, K_W, W_FAR, W_NEAR |
| `lane_mask` | LANE_MASK (bits) |
| `best`, `best_index` | BEST and BEST_INDEX as the loop starts |
| `index`, `index_step` | group 0's index word and the step added per group (u32, wrapping) |
| `fz`, `range` | as above (the loop stores nothing: no `store`) |

`CrowdChooseOut` is what the rest of the routine reads after the loop: `best` (the best score per lane) and
`best_index` (the index word of its group), as the loop leaves them (SPEC.md 3.4). The caller puts these two values
where the routine keeps them and continues after the loop.
