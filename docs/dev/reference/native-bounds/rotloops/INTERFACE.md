# The object's bounding sphere: the C interface

The candidate is one file, `bounds_rotloops.c`, implementing the one function of `bounds_rotloops.h` (this folder).
Plain C (`-std=gnu11`), no C++. The check builds it with `-O2 -ffp-contract=off -fno-strict-aliasing -Wall -Wextra
-Werror`, once for `-march=x86-64-v3` (FMA3, AVX2) and once for plain `-march=x86-64` (no hardware fused
multiply-add). x86 intrinsics are allowed only under the matching preprocessor test (`__FMA__`, `__AVX2__`, ...) with
a portable path beside them. No other source file, no global state that outlives a call (several threads call it at
once), no `-ffast-math` assumptions. Keep contraction off in the file (`#pragma STDC FP_CONTRACT OFF`, and for clang
`#pragma clang fp contract(off)`).

## The function

```
int bounds_rotloops(const BoundsRotloopsCall *call, BoundsRotloopsResult *out, int *reason);
```

| Call field | Meaning (SPEC.md 2) |
|---|---|
| `object` | the object record `O` |
| `system` | the system record `Y` |
| `state` | the new state word |
| `viewers_end` | the viewer list's end marker `end` |
| `listener_method` | the expected listener method `method` |
| `fz` | 1: flush-to-zero is on; 0: off (never another value) |
| `view` | the way to read guest memory (below) |

| Result field | Meaning (SPEC.md 3 to 5) |
|---|---|
| `center[3]` | the centre x, y, z |
| `radius` | the radius |
| `height_reach`, `ground_reach` | the two reaches (`+0` with an empty box) |
| `far_reach_sq`, `half_height` | SPEC.md 4 |
| `margin`, `bias` | the two copies (SPEC.md 2.4) |
| `marks`, `marks_written` | the mark word as stored, and 1 when the pass stores it (SPEC.md 2.1), else 0 |
| `first_viewer` | `Y.first` |

Every float is a binary32 bit pattern in a `uint32_t` (use `memcpy` between `float` and `uint32_t`).

**Returns** 1 with `*reason = BOUNDS_ROTLOOPS_DONE` and every field of `*out` set (`marks` may be anything when
`marks_written` is 0); or 0 with `*reason` one of `BOUNDS_ROTLOOPS_RANGE` (a view came back NULL, or a read overlaps
a stored word: SPEC.md 2.3, condition 7), `_PATH` (a condition of SPEC.md 2.3 marked "leave" or "parent" fails),
`_BOUNDARY` (SPEC.md 1.3), `_VALUE` (a NaN or an infinity, SPEC.md 1.2, or anything else the kernel chooses not to
answer). After a 0, `*out` is not looked at. The kernel never writes guest memory: the hook stores what it hands back.

**Decline codes the check accepts.** On a decline the check accepts any of the four codes `_RANGE`, `_PATH`,
`_BOUNDARY`, `_VALUE`, whichever conditions hold: when several apply (a NaN centre is both a "leave" and a NaN), any
of them is right, and the code is never compared with an expected one; it only feeds the counts the check prints. The
check fails a return of 0 with `*reason` 0 or outside the four, and a return of 1 with `*reason` other than 0.

Answer every ordinary call (finite data, no boundary class, the routine finishing the pass), including with incoming
sticky flags set. A build without a hardware fused multiply-add (`__FMA__` absent) may decline ordinary full boxes
that need `fma`, or compute `fma` exactly in software. If that build answers a full box with clear flags, it must also
answer the same box with any incoming flags.

A call whose result contains a NaN may be declined. The translated code then runs the pass. If the kernel answers,
the check compares the entire result bit for bit, including the NaN's sign, payload and quiet bit. The required
declines in SPEC.md still apply where the routine leaves the stretch, the reads overlap stores, or a product or
fused operation meets the flush boundary class.

## Views

`call->view(at, n)` returns a read-only host pointer to the guest bytes `[at, at + n)`, or NULL when they cannot be
supplied (not mapped, outside the guest window, or inside the routine's own frame). Each request crosses to the host:
ask for one span a record (the part of the record the pass reads), not one per field. And read only on pages the
routine reads or writes on that call: a span is allowed when every 4 KiB page it touches is one the routine touches on
that call. In practice:

| Span | When |
|---|---|
| `O + 0x10 .. O + 0xc0` | always (the routine reads the entity field and stores the state word) |
| `Y + 0x8e0 .. Y + 0x958` | always |
| `L + 0x00 .. + 8`, `T + 0x30 .. + 8` | when `Y.listener` is not 0 |
| `E + 0x2c .. + 4` | when the routine reads `E.kind` (SPEC.md 2.3, condition 3) |
| `E + 0x31c .. E + 0x3c8` | always |
| `E + 0x3c8 .. + 4` (`hi.y`) | only when the box is not empty by x (SPEC.md 2.2) |
| `E + 0x3cc .. + 4` (`hi.z`) | only when the box is empty by neither x nor y |
| `W + 0x150 .. + 8` | when `O.owner` is not 0 |
| `S + 0x38 .. S + 0xb8` | when `S` is not 0 and the box is not empty |
| `S + 0x78 .. S + 0xb0` | when `S` is not 0 and the box is empty |

A record can sit across a page edge, so a span that reaches a field the routine does not read on that call can touch
a page the routine does not; the check fails such a read. Reads on a declined call are not checked (but a NULL view
must decline, never be dereferenced).

## Float environment

The hook enters the kernel through `native_hook::fp::at_game_fz`. MXCSR is `0x1F80` for `fz = 0` and `0x9FC0` for
`fz = 1`, ORed with the calling thread's six incoming sticky exception flags. Both words select round to nearest
and mask host exceptions. `0x9FC0` also enables flush-to-zero and denormals-are-zero. Any of the 64 flag combinations
can be present at either control word. Preserve the control bits and every incoming sticky flag on answer or decline.
Host operations may raise additional sticky flags. The kernel reports no guest cumulative float flags (SPEC.md 1.4).

## What the hook does with the answer

It stores the state word, the mark word (when `marks_written` is 1) and the routine's working copies of the handed-back
values, and puts the values the rest of the routine reads where it reads them; then the routine goes on at the viewer
walk. When the kernel declines, the hook writes nothing and the translated code runs the pass. The hook declines by
itself (before calling the kernel) when the float mode is anything but round to nearest with flush-to-zero on or off.

## What is checked of a call

`check.py` runs the game's own code in an emulator from the pass's start to its end, and the candidate through the
hook, and compares where the kernel answered: every byte of the case's memory, the set of bytes stored, the pages
viewed, and every register the rest of the routine reads at the end; where it declined: that nothing was written, and
that the decline was allowed.
