# Pose evaluator kernels: the C interface

The candidate is one file, `anim_pose.c`, implementing the two functions of `anim_pose.h` (this folder):

```c
int anim_pose_driver_sum(const PoseSumCall *call, uint32_t *sum, uint32_t *write_count, int *why);   /* SPEC.md 3 to 5 */
int anim_pose_descendant_scan(const PoseScanCall *call, uint32_t *write_count, int *why);          /* SPEC.md 6 */
```

Plain C (gnu11), x86-64, SSE2 intrinsics allowed (more behind the compiler's own `__AVX2__` / `__FMA__`), built with
`-std=gnu11 -O2 -ffp-contract=off -fno-strict-aliasing -Wall -Wextra` for both `-march=x86-64-v3` and
`-march=x86-64`, and exact in both. No other source files. It may include `anim_pose.h`, `pose_libm.h` (the arc cosine
and arc tangent of SPEC.md 5.4, ready to call where the build has `__FMA__`), the standard C headers and the
intrinsics headers.

## Common rules

- **Reads.** `call->range(at, n)` gives the host pointer of guest bytes `[at, at + n)` as they were when the call
  began, or NULL when they are not all mapped (decline `POSE_RANGE`). Guest memory is one flat mapping: within a range
  it returned, host and guest addresses differ by the same amount. One request is one crossing to the host: ask for a
  record or an array, not for a field at a time, where the rule below lets you.
- **The read rule.** On a call it answers, a kernel asks only for ranges whose every 4096-byte page is one the game's
  loop reads or writes on that same call. A range that begins and ends on bytes SPEC.md says the loop reads on that
  path, and is shorter than a page, always qualifies. So does a wider range (a whole record) when its first and last
  bytes lie on the same page as a byte the loop certainly reads: one comparison of the addresses' page numbers
  decides. A range the loop would not read on that path, on another page, must not be asked for.
- **Writes.** A kernel never writes guest memory. It returns runs (`PoseWrite`: an address, a length from 1 to 12, the
  bytes) in `call->writes`, at most `call->room` of them (more: decline `POSE_ROOM`), and the caller stores them. The
  runs are exactly the bytes the loop writes, with its values: no byte more, none missing. Before answering, each run
  must be accepted by `call->store(at, n)` (non-zero: all mapped, no byte in the game image); else decline
  `POSE_STORE`.
- **The loop's own stack.** `call->stack` is the routine's stack pointer during the loop. A call in which the loop
  reads or writes a byte of `[stack - 4096, stack + 0x2C0)` is declined (`POSE_ALIAS`, SPEC.md 1.3). A kernel tests
  every range it asks for and every run it returns against that region; a wider range than the loop's own bytes may
  so decline a call a narrower one would answer, and both are correct.
- **Float control.** `call->fz` (the sum only) is non-zero when the call runs with flush-to-zero on, else 0. The caller calls
  a kernel only when the guest's float control is otherwise at its default (round to nearest, no default NaN, no
  traps). The scan has no float operation.
- **Float status: none.** Longshot's translated code raises none of the console's cumulative status flags, so a
  kernel is told every one of them is set already and reports none. SPEC.md 1.2 says which operands and results
  decline a call instead.
- **The host's float environment.** `native_hook::fp::at_game_fz` enters either kernel at x86 MXCSR `0x1F80`, or
  `0x9FC0` when guest FZ is set (FTZ and DAZ on). The caller's six sticky exception flags are ORed into that word.
  All 64 flag combinations can arrive at either setting. On return, preserve the entry controls and each incoming
  sticky flag. The call may accrue host sticky flags. Incoming flags alone never justify a decline.
- **Result.** Return 1 with the outputs filled and `*why = POSE_DONE`, or 0 with `*why` set to a reason below: then
  nothing is stored and the caller runs the game's own loop; the other outputs (`*sum`, `*write_count`, the runs) are
  unspecified on a decline and the caller ignores them. Declines cost speed, not correctness, but a kernel that
  declines ordinary calls does not do its job (HARNESS.md gives the share the reference answers).
- **Threads.** The game runs this routine on several worker threads: no writable globals shared between calls.

| Reason | When |
|---|---|
| `POSE_RANGE` | a range the loop reads is not mapped |
| `POSE_STORE` | a run the call writes cannot be stored |
| `POSE_ALIAS` | a range meets the loop's own stack; a fill's output overlaps the bone record it reads (SPEC.md 5.3); the scan's writes lie inside what it reads (6) |
| `POSE_LINK` | the driver list is a live link to another list (3, step 1) |
| `POSE_PARENT` | a property is inherited from a live parent (1.4) |
| `POSE_KIND` | an input of kind 3 to 8 is not in the cache (3, step 6) |
| `POSE_CURVE` | a curve kind other than 10 and 11 (3, step 7) |
| `POSE_SKELETON` | the skeleton would first bring a bone's transform up to date (2.2, 6) |
| `POSE_VALUE` | a float outside the class of SPEC.md 1.2 |
| `POSE_BUILD` | the build has no fused multiply-add and the call needs one (the end of 3) |
| `POSE_ROOM` | more runs than `room`; a list chain longer than the kernel follows (1.5); a scan outside the limits of SPEC.md 6 |

**Which reasons the check accepts.** `*why` must be `POSE_DONE` exactly when the function returns 1, and one of the
eleven reasons above when it returns 0; any other value fails. The check never compares *which* reason a decline
carries: where several apply (a kernel may meet them in another order than the loop), any of them is right. What it
does hold a kernel to is *whether* a call may be declined:

| Cases (HARNESS.md section 1) | Sum, x86-64-v3 build | Sum, plain x86-64 build | Scan, both builds |
|---|---|---|---|
| ordinary | no decline, except `POSE_VALUE` in at most 2 % of them | `POSE_BUILD` or `POSE_VALUE` only | no decline |
| must be declined | a decline, any reason | a decline, any reason | a decline, any reason |
| the sum or an angle the call stores is a NaN | may decline | may decline | applies to the sum only |
| the rest | a decline (any reason), or an exact answer | the same | the same |

The NaN allowance is determined from the game's result and falls outside the ordinary value-decline budget. The
translated code runs on a decline. An answer must match every bit, including the sign and payload of every NaN.
The FZ boundary cases in SPEC.md 1.2 still require a decline.

## `anim_pose_driver_sum`

Answers one whole pass of the routine's driver loop over a list, from the first driver to the last, or declines it
whole.

| `PoseSumCall` | Meaning |
|---|---|
| `state` | the character's modifier state (SPEC.md 2.1) |
| `list` | the driver list (2.3) |
| `count` | how many drivers the pass sums, from the list's first. The routine has counted the list before the loop and gives at least 1; with 0 the kernel answers a sum of +0, asks for nothing and returns no run |
| `fz`, `stack`, `range`, `store`, `writes`, `room` | as above |

Done: `*sum` is the sum's binary32 bits (SPEC.md 3), and `writes[0, *write_count)` are the fills' runs in the loop's
order: for each bone filled, a run of 12 bytes (its three angle inputs) and a run of 1 byte (its flag byte).
`*write_count` is 0 when no fill stored anything. The caller stores the runs, puts the sum where the routine keeps it
and continues after the loop. Nothing else: the loop's other effects (its stack frame, scratch registers, condition
flags) are dead when it ends.

## `anim_pose_descendant_scan`

Answers one whole scan (both passes), or declines it whole.

| `PoseScanCall` | Meaning |
|---|---|
| `skeleton` | the skeleton (SPEC.md 2.2) |
| `first` | the first bone visited: the changed bone's number plus one (signed) |
| `count` | the hierarchy's id count as the routine read it before the scan. The scan visits `first`, then the bones after it, and stops after the bone `j` for which the low 32 bits of `j` + 1 equal `count` (SPEC.md 6, which also says which scans a kernel declines with `POSE_ROOM`) |
| `stack`, `range`, `store`, `writes`, `room` | as above |

Done: `writes[0, *write_count)` are runs covering exactly the flag bytes the scan sets to 2, and one run for the byte
at skeleton + 0x70 when at least one was set; neighbouring flag bytes may share a run (up to 12 bytes a run). The
order of the runs does not matter (they are disjoint).
