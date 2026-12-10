# The distance walk: the C interface

The candidate is one file, `spatial_walk.c`, implementing the function of `spatial_walk.h` (this folder):

```c
int spatial_walk(const SpatialWalkCall *call, uint32_t *result, int *reason);
```

The crate kernel uses the successful return code 1 for the straight walk and 2 for the stepwise walk. The original kit interface below uses a single successful return code.

Plain C (gnu11), x86-64, built with `-std=gnu11 -O2 -ffp-contract=off -fno-strict-aliasing -Wall -Wextra -Werror` for
both `-march=x86-64-v3` and `-march=x86-64`, and exact in both (FMA3 only behind the compiler's own `__FMA__`). It may
include `spatial_walk.h`, `spatial_arm.h` and the standard C and intrinsics headers. No other files.

## The call

One call answers one whole call of the routine (SPEC.md) or declines it whole.

| Field | Meaning |
|---|---|
| `self` | the walker (SPEC.md 2.1) |
| `other` | the other actor (SPEC.md 2.2) |
| `fz` | nonzero when flush-to-zero is on, 0 when off (SPEC.md 1.4). The caller admits guest FPCR modes with FZ as the only optional bit and sets the host float control as described below |
| `library` | the image locations of the routine's fixed data (SPEC.md 2.7): read them in place through `image`. The caller guarantees `library` and `image` are not NULL, `image_bytes` is not 0, and every library location lies wholly inside the image |
| `view(at, n)` | read only: a host pointer to the guest bytes `[at, at + n)`, contiguous, valid until the call returns; NULL when the caller cannot supply the whole span (not mapped, in a guest stack, outside the guest window). Each request is one crossing to the host |
| `image`, `image_base`, `image_bytes` | the game image, readable in place at `image + (address - image_base)` without a request. A span wholly inside it (a cell, a record that lives in the image) is read there; `view` also serves such a span, and image spans never count for the read rule. A span that is partly inside the image and partly outside is read through `view` (which then returns NULL: `SPATIAL_WALK_RANGE`) |

**Result.** Return 1 with `*result` the routine's return value (0 or 1) and `*reason = SPATIAL_WALK_DONE`; or return 0
with `*reason` one of:

| Reason | When |
|---|---|
| `SPATIAL_WALK_RANGE` | a span the routine reads on this call could not be supplied (`view` returned NULL). The routine would fault, or the data is in a guest stack |
| `SPATIAL_WALK_BOUNDARY` | required: under flush-to-zero a product or fused step the routine performs meets the boundary class (SPEC.md 1.4) |
| `SPATIAL_WALK_VALUE` | any other call the kernel chooses not to answer (for example one with a NaN, an infinity or a subnormal it does not want to follow). Allowed, never needed for exactness; ordinary calls must be answered |

A call whose observable result holds a NaN may be declined. An answered NaN must match the routine bit for bit,
including sign and payload. The distance walk returns only the integer 0 or 1 and has no floating-point outputs,
so this allowance never applies to its return value. Follow SPEC.md for intermediate NaNs and the sentinel.

A decline costs speed, not correctness: the translated routine then runs. A kernel never writes guest memory (the
routine writes none a caller can see). Addresses wrap modulo 2^64; a span that wraps cannot be supplied (`view`
returns NULL): `SPATIAL_WALK_RANGE`.

**What the check accepts.**

- A decline with any of the three reasons above. The check counts declines by reason but does not match the reason
  to the cause: a call that both meets the boundary class and needs a span that cannot be supplied may give either.
- **Required declines** (answering fails): a call on which the routine would fault (a span it reads cannot be
  supplied), a call whose data lies in a guest stack, and a flush-to-zero call on which a product or fused step the
  routine performs meets the boundary class.
- **Required answers** (declining fails): every *ordinary* call. A call is ordinary when none of the above holds and
  every float field it reads is zero, normal and finite, or carries the sentinel's bits (no other NaN, no infinity, no
  subnormal). A pointer the routine does not follow on that call may be anything. All 64 incoming host exception
  masks are valid for each FZ mode. Declining because of an incoming flag fails as an ordinary decline.
- Any other call may be answered or declined.

## Reads: views in bulk, under the page rule

On an answered call every span `view` returns must lie on 4 KiB guest pages that the routine **reads** on that call
(the image needs no view). A view may cover bytes the routine skips; what matters is the pages it touches. So:

- a whole page, or a whole record, is a valid view when the routine reads a byte of each page it touches on that call;
- SPEC.md section 3 lists, step by step, the fields read on each path: a record whose fields are read only on some
  paths may be viewed only once the path is known to read a field on each page the view touches;
- a record can straddle a page boundary: then each page counts separately (check the page numbers, `at >> 12`);
- data reached through a pointer is read only when the routine follows that pointer on that call: view it then, not
  ahead (a pointer the routine does not follow may be wild, and the call must still be answered).

Ask for whole spans: about one view per record or per page (the check prints the views a call), never one per field.
Guest memory is one flat mapping: within a span `view` returned, host and guest addresses differ by the same amount;
never read guest bytes outside the spans `view` returned (or the image).
Read fields with unaligned-safe loads (`memcpy`).

## Float control and status

- `native_hook::fp::at_game_fz` enters with x86 MXCSR `0x1F80` when `fz` is zero or `0x9FC0` when it is nonzero,
  ORed with the thread's prior sticky exception flags (bits 0 to 5). Both words use round to nearest with all
  exceptions masked. FTZ and DAZ are both set when `fz` is nonzero. If the kernel changes the control bits, it
  restores them before returning. The kernel may leave the host status bits as its arithmetic sets them.
  Incoming host flags are independent of the guest's status and cannot be used to decline a call.
- The host's own flush-to-zero is not the Arm's at the boundary: x86 may return either a zero or `±2^-126` for an
  exact result in the class, depending on the operation. Find the class from the exact value (`spatial_arm.h`'s
  `sa_class2` shows one way), not from the host's flushed result.
- **Float status.** Longshot's lift raises none of the Arm's cumulative status flags, so a kernel is told every
  one of them is set already and reports none: there is no status result, and the guest's status (the saturation flag
  included) is left as it was. Which flags an operation would raise decides nothing here.
- `spatial_arm.h` gives the Arm's rules as plain C helpers (NaN choice, the default NaN, flush-to-zero, the fused
  multiply-add with one rounding on both builds, the boundary test). Using them is optional; their results are the
  rules of SPEC.md 1.

## Threads

The game runs the routine on several worker threads at once: no writable globals shared between calls.
