# Occlusion test's hot regions: behavioural spec of two stretches

Two stretches of the game's per-model visibility job, answered on the host with the game's exact results. The job
runs once per model on the module worker threads and on the main thread; for each part of a model it tests the
part's boxes against the view and against a coarse occlusion depth grid, and records which runs of boxes are drawn.
The first stretch is that box loop (section 1: about 30 % of the job's own work in the Market); the second is the
set-up of the job's 33 per-pass records at its start (section 2: about 12 %). This file says what each computes;
`INTERFACE.md` gives the C interface (function names, structures, which argument carries what); `HARNESS.md` says how
a candidate is checked against the game's own routine.

## 0. Conventions

**Floats.** Every float is IEEE binary32, rounded to nearest with ties to even. Each operation below is one IEEE
operation with its own rounding (sum, difference, product), except where a *fused* step is named: `fma(p, q, r)` is
`r + p * q` with one rounding (no rounding of the product). Grouping is exactly as written: `(a + b) + c` is two
sums in that order, and a difference is formed as written (`(-dc) - r` is not `-(dc + r)`: they differ in the sign of a
zero). Operand order inside one sum or one product is free: IEEE's rules for the sign of a zero result are symmetric,
and a NaN's payload and sign never reach a stored byte or a decision (1.9). **The sign of a zero does matter**: it
reaches `est` (1.5 step 3), whose result for `±0` is an infinity of that sign.

**Comparisons** are IEEE comparisons: `a < b`, `a <= b`, `a > b` are false when either operand is a NaN ("ordered");
`not (a < b)` is true then. No comparison here raises anything a kernel reports.

**Integers.** Unless said otherwise, index arithmetic is 32-bit two's complement and wraps; "signed" and "unsigned"
say how a comparison reads its 32 bits. `x >> k` is an arithmetic shift right of a signed 32-bit value by `k mod 32`
(so a shift amount of 32 shifts by 0). **Addresses** are 64-bit: an address is a 64-bit base plus a 64-bit offset, the
offset formed as each field's row says (a signed index is sign-extended to 64 bits before it is multiplied; an
unsigned one zero-extended), and the sum wraps at `2^64`.

**Flush to zero.** `fz` (nonzero: the call runs in the Arm's flush-to-zero mode) changes the arithmetic as the Arm
does, in every operation of section 1, the comparisons included:
- an operand that is subnormal counts as a zero of its sign;
- a result whose exact value (before rounding) is nonzero and below `2^-126` in magnitude is a zero of its sign;
- a zero made either way keeps its sign.

With `fz = 0` subnormal operands and results are kept (gradual underflow).

**Arm helpers.** Three steps follow Arm-defined rules, given as helpers in `vis_occ_arm.h`:
- `est(x)`: the reciprocal estimate of `x` (FPRecipEstimate of the Arm ARM: an 8-bit-accurate table value; zero or a
  value below `2^-128` in magnitude gives an infinity of its sign, an infinity gives a zero, under flush to zero a
  subnormal counts as zero and a value of `2^126` or more gives a zero; a NaN stays a NaN);
- `toint(x)`: conversion to a signed 32-bit integer rounding toward zero; a NaN gives 0, a value beyond the range the
  nearest end of the range (FPToFixed);
- `min2(a, b)`, `max2(a, b)`: the Arm's minimum and maximum (FPMin, FPMax): a NaN operand gives a NaN.

`|p|` below is written `A(p)`: **`A(p) = (p < 0 or p is a NaN) ? -p : p`**, a sign flip of the rounded value where
`p` is negative. Unlike a true absolute value it **leaves `-0` as `-0`**, and this must be kept: a `-0` reach makes
`far` (1.5 step 3) a `-0` where a true absolute value would make it `+0`, and `est` then gives `-∞` instead of `+∞`.
(It also flips a NaN's sign, which reaches nothing.)

---

## 1. The box loop (`vis_occ_boxes`)

**Purpose.** A part of a model has `count` boxes (1 to 65535: the caller never passes 0 nor more than 65535, and a kernel may
rely on it). The loop decides for each box, in order, whether it is *visible*, and writes one *run record* for each
maximal run of consecutive visible boxes. Nothing else is written.

### 1.1 Inputs

Values of the call: `count`; `half` (a float, normally 0.5); `tag` (16 bits); `fz`. Addresses (all guest, 64-bit):

- **the boxes**: box `i` is 32 bytes at `boxes + 32 i` (64-bit): its minimum corner `MN = (MN.x, MN.y, MN.z, MN.w)` (4
  floats at +0) and its maximum corner `MX` (4 floats at +16). The fourth lanes take part in the box test only.
- **the flag table**: the 8-byte cell at `flags_cell` holds the table's address `T`; box `i`'s flag word is the
  32-bit word at `T + 8 i + 4` (64-bit). Its top bit set means "visible without the depth tests".
- **the culling volume** at `volume` (1.2).
- **the view** at `view`, its fields by offset:

| Offset | Field |
|---|---|
| +0x000 | `options` (32 bits): bit 1 set turns the occlusion verdict off (every box that reaches the occlusion test is visible) |
| +0x328 | the screen row `B = (B.x, B.y, B.z, B.w)` (4 floats) |
| +0x338 | the screen row `G = (G.x, G.y, G.z, G.w)` (4 floats) |
| +0x348 | the depth row `D = (D.x, D.y, D.z, D.w)` (4 floats) |
| +0x5c0 | `stride`: the cell grid's row length in cells (signed 32-bit) |
| +0x5c8 | `near` (float) |
| +0x5d0, +0x5d2 | `width`, `height` of the grid (unsigned 16-bit each) |
| +0x5d4 | the scale pair `(SX, SY)` (2 floats) |
| +0x5dc | the offset pair `(OX, OY)` (2 floats) |
| +0x668 | `cells`: the cell grid's address (64-bit) |
| +0x6a0 | `threshold` (float) |
| +0x6b0 | `tile_count` (unsigned 32-bit) |
| +0x6b8 | `tiles`: the tile table's address (64-bit) |
| +0x6c0 | `level_count` (unsigned 32-bit) |
| +0x6c8 | `levels`: the level table's address (64-bit) |
| +0x6da | `top`: the top pyramid level (signed 8-bit) |
| +0x6df | `corner_mode` (8 bits) |

- **a level** (6 bytes at `levels + 6 l`, `l` an unsigned 32-bit index zero-extended, the product 64-bit): `lw`
  (unsigned 16-bit at +0), the level's row length in tiles; `lbase` (unsigned 16-bit at +4), its first tile's index.
  The 16 bits at +2 are not read.
- **a tile** (12 bytes at `tiles + 12 t`, with the 32-bit index `t` read as a **signed** number, sign-extended to 64
  bits, the product 64-bit): `tmin` (float at +0), `tmax` (float at +4), `tflags` (8 bits at +8).
- **a cell** (8 bytes): `cdepth` (float at +0), `cflags` (8 bits at +7).

### 1.2 The box test

`visible_to_volume(box)` is 1 or 0. The volume's fields: its own box `VMN` (4 floats at +0x00), `VMX` (4 floats at
+0x10); `planes` (signed 32-bit at +0xe0); `use_box` (32 bits at +0xe4); plane `k` is 4 floats `P` at
`volume + 0x20 + 32 k` and its distance `d` (a float) at `volume + 0x30 + 32 k` (`k` zero-extended, 64-bit).

1. If `use_box != 0`: if for any of the four lanes `VMN[l] > MX[l]`, the result is 0; else if for any lane
   `MN[l] > VMX[l]`, the result is 0.
2. If `planes < 1` (signed): the result is 1.
3. For `k = 0, 1, ...` up to `planes - 1`: per lane `l` the box corner `C[l] = (P[l] >= 0) ? MN[l] : MX[l]` (a NaN
   `P[l]` picks `MX[l]`), the products `Q[l] = P[l] * C[l]` (all four lanes), and
   `s = ((Q[0] + Q[2]) + (Q[1] + Q[3])) + d`. If `s > 0` the result is 0 (no further plane is read). After the last
   plane the result is 1: a plane whose `s` is a NaN does not cull.

### 1.3 The loop

```
i = 0
while i < count:
    if not visible(i): i = i + 1; continue
    j = i + 1
    while j < count and visible(j): j = j + 1
    write the record (i, j - i, tag)        -- 1.6
    i = j + 1
```

Every box is judged exactly once, in increasing order; the box that ends a run (box `j`, when `j < count`) is not
visible and is not judged again. `visible(i)` is 1.4. The records, three unsigned 16-bit numbers each (the first
box's index, the run's length, `tag`), are the loop's only output.

### 1.4 Whether a box is visible

For box `i`, in this order:
1. If `visible_to_volume(box i)` is 0: not visible.
2. Read box `i`'s flag word (1.1); if its top bit is set: visible.
3. The centre and the half extents, with `h = half`:
   `cx = h * (MN.x + MX.x)`, `cy = h * (MN.y + MX.y)`, `cz = h * (MN.z + MX.z)`,
   `ex = h * (MX.x - MN.x)`, `ey = h * (MX.y - MN.y)`, `ez = h * (MX.z - MN.z)`.
4. The depth of the centre and the box's reach along the depth row:
   `dc = D.w + fma(D.z, cz, fma(D.x, cx, D.y * cy))`;
   `r = A(D.z * ez) + (A(D.x * ex) + A(D.y * ey))`;
   `depth = (-dc) - r` (the box's nearest depth; `-dc` is exact, a sign flip).
5. If `depth < threshold`: visible. Otherwise (a NaN `depth` included) the box is visible exactly when the occlusion
   test (1.5) says it is not occluded.

### 1.5 The occlusion test

With `cx, cy, cz, ex, ey, ez, dc, r, depth` from 1.4:

1. **Mode.** Read the rows `B` and `G` and `corner_mode`. If `corner_mode == 1` the game takes another way here (it
   calls out): decline `VIS_OCC_MODE`.
2. **The screen box.**
   `X = B.w + fma(B.z, cz, fma(B.x, cx, B.y * cy))`, `Y = G.w + fma(G.z, cz, fma(G.x, cx, G.y * cy))`;
   `RX = (A(B.x * ex) + A(B.y * ey)) + A(B.z * ez)`, `RY = (A(G.x * ex) + A(G.y * ey)) + A(G.z * ez)`.
3. **The two inverse depths.** `far = r - dc` (formed as written, its zero's sign included); `nr = (near > depth) ?
   near : depth` (the bits of the one chosen, unchanged, even a subnormal `near` under flush to zero); `EF = est(far)`,
   `EN = est(nr)`.
4. **The bounds.** With `XL = X - RX`, `YL = Y - RY`, `XH = X + RX`, `YH = Y + RY` (each one rounding):
   `xlo = min2(EF * XL, EN * XL)`, `ylo = min2(EF * YL, EN * YL)`, `xhi = max2(EF * XH, EN * XH)`,
   `yhi = max2(EF * YH, EN * YH)`.
5. **On the grid.** `ix0 = toint(fma(xlo, SX, OX))`, `iy0 = toint(fma(ylo, SY, OY))`,
   `ix1 = toint(fma(xhi, SX, OX))`, `iy1 = toint(fma(yhi, SY, OY))`. Then, signed, with wrapping differences:
   `xmin = max(ix0, 0)`, `xmax = min(ix1, width)`, `ymin = max(height - iy1, 0)`, `ymax = min(height - iy0, height)`
   (the grid's rows run the other way). The bounds are inclusive: `xmax` can be `width` and `ymax` can be `height`, one
   column and one row past the grid's last; those cells are read like any other (the grid holds them).
6. **How the test ends.** The test ends in one of three ways: *visible* (a tile or a cell says so, below); *undecided
   at a level* (the pyramid gives up on that level, below); or with a *verdict*. When it ends with a verdict, the box is
   **occluded exactly when bit 1 of `options` is clear and, if the verdict came from the cells (step 8), no cell the
   cells' scan looked at has bit 0 or bit 1 of its `cflags` set**; otherwise it is visible.
7. **The pyramid**, only when `top >= 0` (signed). For `L = top, top - 1, ..., 0`:
   - `sh = L + 1` (so the shift is by `(L + 1) mod 32`: `L = 31` shifts by 0); `ya = ymin >> sh`, `yb = ymax >> sh`;
     if `ya > yb` (signed): the test ends with a verdict. `xa = xmin >> sh`, `xb = xmax >> sh`; if `xa > xb`: the test
     ends with a verdict.
   - The level `l = (L < level_count, unsigned) ? L : 0`; its `lw`, `lbase`.
   - For each row `y = ya .. yb` (inclusive) and in it each `x = xa .. xb` in order: the tile index
     `t = lbase + y * lw + x` (32-bit, wrapping), then `t' = (t < tile_count, unsigned) ? t : 0`. With that tile:
     - if `depth < tmin`: **visible** (the test ends);
     - else if `(tflags AND 3) != 0` (bit 0 or bit 1 set): undecided at this level;
     - else if `not (tmax < depth)`: undecided at this level;
     - else the next tile.
     Undecided at level `L`: stop scanning it and go down one level (from `L = 0`: to the cells, step 8).
   - When every tile of the level's rectangle was passed: the test ends with a verdict.
8. **The cells** (when `top < 0`, or when level 0 was undecided). If `ymin > ymax` or `xmin > xmax` (signed): the
   test ends with a verdict (no cell looked at). Else for each row `y = ymin .. ymax` and in it each `x = xmin .. xmax`
   in order, the cell at `cells + stride * 8 * y + 8 * x` (`stride` sign-extended to 64 bits, the product 64-bit; `y`
   and `x` zero-extended, being non-negative):
   - if `depth < cdepth`: **visible** (the test ends);
   - else note the cell's `cflags`.
   After the last cell the test ends with a verdict.

The pyramid and the cells only read; the tile and level indices are clamped as said, the cell coordinates are not
(the rectangle is clamped in step 5, inclusively).

### 1.6 The records and the cursor

The records go one after another from the call's `cursor`: record `k` is the 6 bytes at `cursor + 6 k`: the first
box's index, the run's length and `tag`, each unsigned 16-bit little-endian. The loop also leaves the cursor after
its last record (`cursor + 6 runs`) in the frame's cursor slot (INTERFACE.md). When record `k` is to be written and
the cursor at that record, `cursor + 6 k` (64-bit, wrapping), is 0, the game calls out instead: decline
`VIS_OCC_CURSOR`. A call that writes no record writes nothing at all, whatever the cursor. A records range that wraps
past `2^64` is never accepted by `store` (decline `VIS_OCC_STORE`).

### 1.7 Reading, aliasing, storing

- **What is read, and when.** The loop reads only what the path of each box needs, in this order:
  - the box test (1.2): the volume's `use_box`. When it is nonzero: box `i`'s maximum corner and `VMN`; then, only if
    that comparison did not cull, box `i`'s minimum corner and `VMX`. Then `planes`; when `planes >= 1`, both of box
    `i`'s corners (all 32 bytes, whatever the planes' signs) and each plane (`P` and `d`) in turn up to the one that
    culls. A box whose test reads neither corner (`use_box` zero and `planes < 1`) is not read there;
  - the flag table's cell (when a box first passes the box test) and the box's flag word;
  - when the flag word lets the depth test run: both of box `i`'s corners, the view's depth row and `threshold`;
  - at an occlusion test: the rows `B` and `G` and `corner_mode`; then `near`, `width`, `height`, the two pairs,
    `options` and `top`; `tile_count`, `tiles`, `level_count`, `levels` only when `top >= 0`; each level visited;
  - of each tile visited: `tmin`; then, only if it did not decide, `tflags`; then, only if `tflags` did not decide,
    `tmax`;
  - `stride` and `cells` only when the cell rectangle is not empty; of each cell visited, `cdepth`, then (only if it
    did not decide) `cflags`.

  A range that is not mapped: decline `VIS_OCC_RANGE` (the game would fault). The frame's slots (below) are the
  caller's to read: a kernel needs no range there.
- **Aliasing.** Decline `VIS_OCC_ALIAS` when the records the call writes overlap any byte the loop reads (the boxes,
  the flag table and its cell, the volume and its planes, the view, the levels, tiles and cells it visits) or the
  routine's own slots in its frame, `[frame + 0x78, frame + 0x180)`. A kernel may decline more widely (for example
  against the whole of a table).
- **Storing.** A done call that writes records must have both the records' range and the cursor slot (8 bytes at
  `frame + 0xd0`) accepted by the call's `store`; else decline `VIS_OCC_STORE`.

### 1.8 What flush to zero decides

Under flush to zero the Arm flushes a result that is tiny *before* rounding; main's lift of the routine rounds first
and keeps a result that rounds up to `2^-126`. Where an operation's exact value lies in `[2^-126 - 2^-150, 2^-126)` in
magnitude the two differ, and the call must be left to the lift. The rule: **under flush to zero, decline
`VIS_OCC_VALUE` when any product or fused step of the call (1.2 step 3, 1.4 steps 3 and 4, 1.5 steps 2, 4 and 5) has
an exact (unrounded) value, with subnormal operands taken as zero, that is nonzero and below `2^-126` in magnitude**
(it underflows). Every value of the class does, so this is a superset of it; in ordinary calls nothing underflows.
The rule is on the exact value, not on what the host's arithmetic returns: a host with flush-to-zero may return
`2^-126` for such a step, or zero, and neither tells the case apart by itself. A fused step whose exact value is zero
(exact cancellation, `p * q == -r`) does not underflow and is not declined. A sum or a difference cannot meet the class
(the exact value of a sum of two binary32 values is a multiple of `2^-149`, and no such multiple lies in the interval),
nor can an estimate, so neither is part of the rule.

With `fz = 0` nothing is declined for its value: subnormal operands and results are IEEE's.

### 1.9 What does not matter, and what does

The records hold indices only: every float result reaches them through a comparison, through `est` or through
`toint`. A NaN's payload and sign never change the outcome (`est`, `min2`, `max2` keep a NaN a NaN; `toint` of a NaN
is 0; a comparison is false either way). The sign of a zero does change it, through `est` (0's conventions above): keep
every zero's sign as the formulas make it. Overflow to an infinity is IEEE's and matters like any value.

### 1.10 Which decline

A call may meet more than one reason to decline. The reason a kernel reports should be the first the game's path
meets: boxes in increasing order, within a box in the order of 1.4 and 1.5 (`VIS_OCC_RANGE` at the read, `VIS_OCC_MODE`
at step 1 of 1.5, `VIS_OCC_CURSOR` when the record is due), `VIS_OCC_VALUE` once the loop's arithmetic is done, then
`VIS_OCC_ALIAS`, then `VIS_OCC_STORE`. The check accepts any reason of the table in INTERFACE.md on a call that may be
declined (INTERFACE.md, "Result").

---

## 2. The frame records (`vis_occ_records`)

**Purpose.** At the start of a pass the job sets 33 records of 56 bytes each, consecutive in its frame, to their
starting state. The call has no inputs; the records' base address is the hook's (INTERFACE.md).

In each record, the bytes written and their values (offsets in the record; all multi-byte values little-endian):

| Bytes | Value |
|---|---|
| [0, 27) | zero |
| 27 | 4 |
| [28, 40) | zero |
| [40, 44) | the float 1.0 |
| 44 | zero |
| [48, 52) | zero |

Bytes 45, 46, 47 and [52, 56) of each record are **not** written: they keep whatever the frame held. The call is
always done.
