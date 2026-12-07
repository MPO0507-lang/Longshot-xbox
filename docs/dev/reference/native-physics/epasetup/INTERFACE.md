# EPA plane set-up: the C interface

The candidate is one file, `physics_epasetup.c`, implementing `physics_epasetup` of `physics_epasetup.h`:

```c
int physics_epasetup(const EpaSetupCall *call, EpaSetupOut *out, uint32_t *raised);
```

Plain C (gnu11), x86-64, built with `-std=gnu11 -O2 -ffp-contract=off -fno-strict-aliasing -Wall -Wextra -Werror` for `-march=x86-64-v3` and for `-march=x86-64`, exact in both. SSE2 always; SSE4.1 and AVX2 behind the compiler's `__SSE4_1__` and `__AVX2__`. No other source file, no C++. It may include `physics_epasetup.h`, the standard C headers and the intrinsics headers.

## The call

| Field | Meaning |
|---|---|
| `state` | guest address `S` of the solver state (SPEC.md section 1) |
| `table` | guest address of the constant table (SPEC.md section 2) |
| `table_cell` | guest address of the eight-byte cell holding the second table's address |
| `flush_to_zero` | 1 when the call runs with flush to zero, else 0 (the caller passes no other value) |
| `status_already_set` | always `0x9f`: every cumulative float status flag is already set (a kernel may ignore it) |
| `view` | `view(a, n)`: a host pointer to readable guest bytes `[a, a + n)`, or NULL when they are not all mapped |
| `image` | the same for bytes inside the game image (always mapped, never written); NULL outside the image |

Addresses are full 64-bit values: guest data lives at 64 GB and up to just below 2^39. Asking for a view reads nothing and may be repeated; within one view host and guest addresses differ by a constant. Ask for **one view per block**: the state's span `[S + EPA_SETUP_SPAN_START, S + EPA_SETUP_SPAN_END)` (every field of SPEC.md section 1 lies in it) as one view at the start of the call, and one view per constant read, of the bytes the routine reads there, asked for only when the first face that uses it is reached: 8 bytes at `table + 0x60` (`scale` is the first single) and 16 bytes at `table + 0xd0` (`factor` the first) for the first face on path 0; the 8-byte cell, then 16 bytes at second table + 0x60 (`scale2` the first) for the first face on path 1. Try `image` first, then `view` (the cell's target may lie outside the image). A refused view: decline `EPA_SETUP_RANGE`. A call whose faces all take path 0 never asks for the cell.

## Reads

On every call, read guest memory only where the routine reads on that call, in SPEC.md's order of steps: never a page the routine neither reads nor writes on the call (the check makes such pages inaccessible while the candidate runs, so a read there fails the check). A view may span bytes the routine does not read; dereferencing them is what counts. In particular:

- always: `vertex_count`, `horizon`, `spare`, `mark`, `head`, and the `next` words SPEC.md 3.1 to 3.3 name;
- only when `n ≥ 1`: `first_edge`, and per face `next[f]`, the vertex bytes of `e` and of `after(e)`, `edge_by_vertex[u]`, the face's three vertex rows, `t`, `P`;
- only for a face on path 0: `scale` and `factor`; only for a face on path 1: the table cell, `scale2`, `Q` and `eps`.

## What a done call leaves

A kernel never writes guest memory (the check makes every page read-only while it runs). It returns `EPA_SETUP_DONE` with `*out` filled; the caller then stores what `out` describes, in this order, and nothing else (`shim_epasetup.c` in the porter's kit is that store step):

| `out` field | Stored by the caller |
|---|---|
| `took_fresh`, `fresh_index` | when `took_fresh`: `next[fresh_index] = fresh_index + 1`, `next[fresh_index + 1] = fresh_index + 2`, `mark`, `spare` |
| `retired`, `retired_face[]` | for each retired face `h`, in order: `normal[h]` = 16 zero bytes, `distance[h]` = the bits `0xff7fffee`; then, when `retired > 0`, `spare` and `head` |
| `mark`, `spare`, `head` | the final values of those words (stored only as the two rows above say) |
| `closing_index`, `closing_value` | always: `next[closing_index] = closing_value` (SPEC.md 3.3) |
| `faces`, `face[]` | for each face in order (SPEC.md 3.4): its entries 0 to 2 (link half, vertex byte), the link half of entry `edge` (`edge_link`), `anchor`, `normal`, `path`, `inverse_length`, `tolerance`, `distance`; and when `path` is 1, `snapped` and `residual` |

`faces` is `n` (0 when `n < 1`). Floats are their bits. The caller stores exactly these bytes: a field the routine writes several times (a `next` word written by the fresh step and again by the closing step, `normal[f]` on path 1) is stored with its final value, and a face listed twice is stored twice in order. The check compares the set of bytes stored with the set the routine writes, byte for byte, and every stored value with the routine's.

## Results

Return one of:

| Result | When |
|---|---|
| `EPA_SETUP_DONE` | the call is answered: `*out` filled |
| `EPA_SETUP_RANGE` | a view was refused |
| `EPA_SETUP_INDEX` | a count, an index or an overlap outside the class below (constants inside the state included) |
| `EPA_SETUP_FLOAT` | a value outside the class below, or the required decline of SPEC.md section 6 |

**Which code.** The check accepts any of the three decline codes for any call it allows to be declined; it only counts them by code. When several apply, use the one met first in SPEC.md's order of steps (a refused view before anything read through it); the codes are for Longshot's counters, not for correctness.

On a decline `*out` is ignored and the game's code runs. Set `*raised` to zero on every return: the kernel reports no float status. Longshot's lift raises none of the Arm's cumulative status flags, so the guest's status is left as it was.

**Required declines.** Under flush to zero, a call in which an operation of SPEC.md section 6 has an exact value in `[2^-126 - 2^-150, 2^-126)` must be declined (with any code; `EPA_SETUP_FLOAT` is the one to count it under), even when every byte would equal the Arm's. A call on which the routine faults (an index that leaves guest data) must be declined; no view a kernel is given then covers the bytes, so this follows from range-checking each access.

## Which calls must be answered

A kernel may decline any call outside this class. It must answer every call in it, at either float mode, in both builds. SPEC.md defines every byte only inside the class's index, overlap and constant rules; a call that breaks one of those should be declined. A call inside them but outside the ordinary-values rule may be answered if every byte is SPEC.md's (the check compares every answer with the Arm's).

- **Views.** The state's span and the constants the call reads are mapped.
- **Counts.** `0 ≤ n ≤ 128` and `0 ≤ k ≤ 128` (`n = horizon`, `k = spare`).
- **Indices in bounds.** Every face index the call uses is in `[0, 128)`: the fresh step's `j` and `j + 1` (so `0 ≤ j ≤ 126`), every retired face, `mark - 1` in the closing step (`1 ≤ mark ≤ 128` as it stands there), every face on the closing walk and its end, and, when `n ≥ 1`, `head` and every face of the fan. Every horizon entry `e_i` is in `[0, 512)`. The low byte of `vertex_count - 1` and every vertex byte the fan reads are below 64.
- **No overlap.** No horizon entry `e_i`, nor `after(e_i)`, lies in a face of the fan. (Faces of the fan may repeat, and retired faces may be faces of the fan: the stores in order give the routine's result.)
- **Constants outside the state.** None of the constant bytes a call reads (`table + 0x60` to `+ 0x68`, `table + 0xd0` to `+ 0xe0`, the cell, second table `+ 0x60` to `+ 0x70`) lies in the state's span. (In the game the tables are read-only data in the image; a constant inside the span could change between faces, SPEC.md section 2.)
- **Ordinary values.** For every face of the fan, on its path: the x, y and z of `A`, `B` and `C`, and of `P`; on path 0 `scale` and `factor`; on path 1 the four singles of `Q`, `eps` and `scale2`; and every single-precision result SPEC.md section 5 computes from them (the edges, products, differences, sums, squares, square roots, quotients, narrowed values, snapped values, `dot`, `dist0`, the steps of `tol` and `eps_bound`, the distances and the final normal), **computed with flush to zero off** (IEEE 754 with gradual underflow, rounded to single), is zero or finite with magnitude at least `2^-125`. The threshold `t` may be anything, and the `w` lanes of `A`, `B`, `C` and `P` too.

In this class flush to zero changes nothing: every operand is zero or at least `2^-125`; a result that rounds (with gradual underflow) to at least `2^-125` has an exact value above `2^-126`, and one that rounds to zero has an exact value of magnitude at most `2^-150`, which the Arm under flush to zero also turns into that zero; so flush to zero flushes nothing that matters, raises no round-up class value (SPEC.md section 6 can only meet calls outside this class), and gives the same bits as gradual underflow. The doubles are exact as SPEC.md 5.4 says, and x86 IEEE arithmetic in the written order gives the Arm's bits. 

## The host's float environment

The kernel is entered with MXCSR at round to nearest, flush-to-zero and denormals-are-zero off and all exceptions masked; its status bits may hold anything. If it changes MXCSR it restores it before returning.

## Threads

The game runs this routine on several worker threads at once: no writable globals shared between calls. `EpaSetupOut` is the caller's (it is about 14 KB).
