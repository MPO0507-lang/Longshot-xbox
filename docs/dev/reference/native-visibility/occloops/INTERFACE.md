# Occlusion stretches: the C interface

The candidate is one file, `vis_occloops.c`, implementing the two functions of `vis_occloops.h` (this folder):

```c
int vis_occ_boxes(const VisOccBoxesCall *call, VisOccBoxesOut *out, int *why);  /* SPEC.md section 1 */
int vis_occ_records(VisOccRecordsOut *out);                                       /* SPEC.md section 2 */
```

Plain C (gnu11), x86-64, SSE2 intrinsics allowed (SSE4.1 / AVX2 / FMA3 behind the compiler's own `__SSE4_1__`,
`__AVX2__`, `__FMA__`), built with `-std=gnu11 -O2 -ffp-contract=off -fno-strict-aliasing -Wall -Wextra -Werror` for
both `-march=x86-64-v3` and `-march=x86-64`, and exact in both. No C++, no other source files, no build files. It may
include `vis_occloops.h`, `vis_occ_arm.h` (the Arm's float rules as helpers: SPEC.md 0, "Arm helpers") and the
standard C headers and intrinsics headers.

## Common rules

- **Reads.** `call->range(a, n)` gives the host pointer of guest bytes `[a, a + n)`, or NULL when they are not all
  mapped (decline `VIS_OCC_RANGE`). Guest memory is one flat mapping: within a range `range` returned, host and guest
  addresses differ by the same amount. **Asking for a range counts as touching every 4 KiB page it covers**, and a
  call may touch only pages the game's routine itself reads or writes on that call (the read rule). So ask for a range
  only when SPEC.md 1.7 says the routine reads it, and only for the bytes read then: a box's maximum corner before its
  minimum corner, a tile's `tmin` before its other fields, a cell's depth before its flags byte, each view field group
  when the path first reads it. One range per record or per field group, not one per float: each `range` call costs a
  function call.
- **Writes.** A kernel never writes guest memory. It returns the bytes to store, and the caller stores them. Every
  region a done call writes must first be accepted by `call->store(a, n)` (non-NULL: all mapped, none in the game
  image); else decline `VIS_OCC_STORE`.
- **Float control.** `call->fz` is nonzero when the call runs with flush-to-zero on (the caller passes 1), else 0. The caller calls the box loop's
  kernel only when the guest's float control is at its default (round to nearest, no default NaN) apart from
  flush-to-zero.
- **Float status: none.** Longshot's lift raises none of the Arm's cumulative status flags, so a kernel is told every
  one is set already and reports none: there is no status result, and the guest's status is left as it was. SPEC.md
  1.8 says where an operation's outcome still decides a decline. Nothing here sets the saturation flag.
- **The host's float environment.** A kernel is entered with MXCSR at round to nearest, flush-to-zero and
  denormals-are-zero off, all exceptions masked (status flags: anything). If it changes MXCSR it puts it back before
  returning. Under flush to zero, MXCSR with both flush-to-zero and denormals-are-zero set reads subnormal operands as
  zeros as the Arm does, and flushes subnormal results; but whether it returns zero or `2^-126` for a result whose
  exact value lies just below `2^-126` is not something to rely on. That is exactly the class SPEC.md 1.8 declines, and
  a kernel must find it from the exact value of the step, not from the host's result. A file compiled with
  `#pragma STDC FENV_ACCESS ON` keeps the compiler from moving float operations across the MXCSR change.
- **Result.** Return 1 with the output filled and `*why = VIS_OCC_DONE`, or 0 with `*why` set to a reason below: then
  nothing is stored, and the caller runs the game's own code for the stretch. Declines cost speed, not correctness, but
  a kernel that declines ordinary calls does not do its job (HARNESS.md).
- **What the check accepts.** A decline is accepted on any call, with any of the six reasons of the table below
  (`VIS_OCC_RANGE` to `VIS_OCC_CURSOR`); the check does not judge which of several applicable reasons is reported
  (SPEC.md 1.10 gives the order a kernel should follow). A decline whose `*why` is `VIS_OCC_DONE` or outside the table
  fails, and so does a decline that changed anything. An answer fails where a decline is required: the routine cannot
  finish inside the stretch (a corner-mode test, a record due at a null cursor, a read the game would fault on), a
  record would go into the game image, or a product or fused step meets the flush-to-zero class of SPEC.md 1.8.
- **Threads.** The game runs these stretches on several threads at once: no writable globals shared between calls.

| Reason | When |
|---|---|
| `VIS_OCC_RANGE` | a range the loop reads is not mapped |
| `VIS_OCC_STORE` | a region the call writes is not mapped, or lies (in part) in the game image |
| `VIS_OCC_ALIAS` | the run records overlap bytes the loop reads, or the routine's slots in its frame (SPEC.md 1.7) |
| `VIS_OCC_VALUE` | under flush to zero, a product or fused step has a nonzero exact value below `2^-126` (SPEC.md 1.8) |
| `VIS_OCC_MODE` | an occlusion test is needed and the view's corner mode is 1 (SPEC.md 1.5) |
| `VIS_OCC_CURSOR` | a run record is due and the cursor at it is 0 (SPEC.md 1.6) |

## The box loop: `vis_occ_boxes`

Answers the whole loop over one part's boxes, or declines it whole. The arguments, by meaning (all guest addresses
but the values):

| `VisOccBoxesCall` | Meaning |
|---|---|
| `view` | the occlusion view (SPEC.md 1.1) |
| `volume` | the culling volume of the box test (SPEC.md 1.2) |
| `boxes` | the part's first box; box `i` at `boxes + 32 i` |
| `flags_cell` | the 8-byte cell holding the address of the boxes' flag table |
| `cursor` | where the first run record goes; 0 when there is none |
| `frame` | the routine's stack pointer: its slots the loop reads lie in `[frame + 0x78, frame + 0x180)`, its cursor slot is the 8 bytes at `frame + 0xd0`. The caller reads these slots and passes their values in the fields here; a kernel uses `frame` only for SPEC.md 1.7's alias rule and need not read the slots (it may: the routine reads them) |
| `count` | the number of boxes, 1 to 65535 (never 0 nor more than 65535: a kernel may rely on it) |
| `half` | the half factor (binary32 bits) |
| `tag` | the third field of every run record |
| `fz`, `range`, `store` | as above |

What a done call leaves, `VisOccBoxesOut`:

| Field | Meaning |
|---|---|
| `runs` | the number of run records the loop writes (0 or more) |
| `cursor` | the cursor after the loop: `call->cursor + 6 runs` |
| `records` | the caller's buffer, at least `6 * VIS_OCC_MAX_RUNS(count)` bytes: the records as stored, 6 bytes each (SPEC.md 1.6) |

The caller stores `records[0 .. 6 runs)` at `call->cursor` and then, when `runs > 0`, `cursor` (8 bytes,
little-endian) at `frame + 0xd0`; when `runs` is 0 it stores nothing. Everything else the routine reads after the
loop (registers) is the caller's to set: a kernel computes none of it.

## The frame records: `vis_occ_records`

No inputs: fills `out->bytes` with the 33 records of SPEC.md 2, record `r` at `56 r`. The caller stores, of each
record, the bytes `[0, 45)` and `[48, 52)` at the records' base in the routine's frame, and nothing else. Always done.
