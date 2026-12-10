# The actor distance walk: behavioural spec

One routine of the game's actor update, with the three small routines it calls (a range test between two points, the
extent of a body, and a region test), to be answered on the host with the game's exact result. It decides whether a
walker actor's recorded points come near another actor. It returns 1 (no recorded point is near, or the other actor
is inside an exempting region) or 0, and writes no memory a caller can see.

This file says what the routine computes. `INTERFACE.md` gives the C interface, `spatial_walk.h` the declarations and
the routine's fixed kind identifiers, `spatial_arm.h` optional helpers for the float rules of section 1, `HARNESS.md`
how a candidate is checked.

## 1. Conventions

### 1.1 Values

Every float is IEEE binary32. A value is named by its meaning; `raw(r + k)` is the 32-bit word at byte offset k of
record r taken as bits. Records are little-endian, fields unaligned-safe. Pointers are 64-bit guest addresses;
address arithmetic (`r + k`, `bp + q`, `set + 64 n`, `hp + ho`) wraps modulo 2^64, and a span that wraps cannot be
supplied (INTERFACE.md: `SPATIAL_WALK_RANGE`).

The *sentinel* is the bit pattern `0x7fc00000` (the Arm's default NaN). The game stores it in a float field to mean
"unset"; the routine compares bit patterns with it in several places (said where). Every constant below
(`-1.0`, `+0`, `0.5`, `1`, `2`, `5`, `10`, `40`, `50`, `70`, `100`, `160`, `-250`, and the bonus values of the header)
is an exact binary32 value.

### 1.2 Operations

Every operation rounds once, to nearest even. `a + b`, `a - b`, `a × b` are single operations; `fused(acc + a × b)`
is one fused multiply-add (the exact `acc + a·b`, rounded once); `sqrt(a)` the square root. There is no other
arithmetic: no division, no conversion, no estimate. Grouping is exactly as written. The operand order as written
matters only for which NaN is kept:

- **NaN operands.** The result is the first signalling NaN among the operands, made quiet (bit 22 set), else the first
  quiet NaN, unchanged. "First" is the order written: `a` before `b`; for `fused(acc + a × b)` the order is `acc`, `a`,
  `b`. Exception: a fused step whose `acc` is a quiet NaN and whose factors are an infinity and a zero gives the default
  NaN.
- **NaNs made by an operation** from operands that are not NaNs (`inf - inf`, `0 × inf`, the square root of a negative
  nonzero value) are the default NaN, bits `0x7fc00000` (the sentinel). A square root of a NaN is that NaN made quiet;
  of `-0` is `-0`.
- `|v|` clears the sign bit, `-v` flips it; neither is an operation (no flush, no NaN rule): a NaN keeps its payload.
- **Selections** (`c ? a : b`) copy the chosen value's bits exactly.

### 1.3 Comparisons

`a < b`, `a <= b`, `a > b`, `a >= b` are ordered: **false when either operand is a NaN**. `+0` equals `-0`. Where the
routine's test is true for a NaN operand, this spec says so explicitly ("`a > b` or unordered").

### 1.4 Flush-to-zero and the boundary class

The call's float control is round to nearest with flush-to-zero (`fz`) on or off; nothing else (the caller declines
other modes).

- With `fz` on, every operation and every comparison reads a subnormal operand as a zero of the same sign, and an
  operation whose exact result is nonzero and below `2^-126` in magnitude gives a zero of the same sign. Selections,
  `|v|` and `-v` never flush: a raw field may stay subnormal until an operation or a comparison reads it.
- With `fz` off nothing is flushed (IEEE gradual underflow).
- **The boundary class.** With `fz` on, an operation whose exact value `v` satisfies `2^-126 - 2^-150 <= |v| < 2^-126`:
  the Arm gives a zero of `v`'s sign, but main's lift (round first, then flush) gives `±2^-126`. A call in which any
  product or fused step that the routine performs meets this class **must be declined**, whatever the final answer.
  The reason to give is `SPATIAL_WALK_BOUNDARY`; when the same call also needs a span that cannot be supplied, either
  reason is accepted (INTERFACE.md). The operations that can meet it are named where they occur (marked **[class]**). The
  others cannot:
  - a sum or difference of two floats is a multiple of `2^-149`, and no such multiple lies in the class;
  - a square `a × a` of a float: `a²` is never in the class (the largest float below `2^-63` squares to
    `2^-126(1 - 2^-23 + 2^-48)`, below the class, and `2^-63` squares to `2^-126`);
  - the sums of squares (`d × d`, then `fused(acc + e × e)`, and once more): under `fz` the first square is `+0` or at
    least `2^-126`, so each partial sum is a square alone (not in the class) or at least `2^-126`;
  - square roots of values that are zero or at least `2^-126` (with `fz`) are zero or at least `2^-63`.

### 1.5 Concurrency

Other threads may write the walker's slot word (2.1) while the routine runs. The routine takes the word anew for each
slot; with no other writer every reading agrees, and a kernel reads the word once (that is one of the outcomes the
routine itself can produce). The same holds for every other field: a kernel reads each once.

## 2. The data

All offsets in bytes.

### 2.1 The walker (`self`)

| Field | Offset | Meaning |
|---|---|---|
| `skip` | `+0xe8`, byte | bit 0 set: the walk is off |
| `exempt` | `+0xe9`, byte | bit 0: the walker may get the fixed `-250` bonus (3.5) |
| `points` | `+0x10` | 14 points, 12 bytes each (x, y, z floats): point `i` at `+0x10 + 12 i`. A point whose x field is the sentinel is empty |
| `slot word` | `+0xb8`, u32 | bit `k` chooses point `2k` (clear) or `2k + 1` (set) of slot `k` |

### 2.2 The other actor (`other`)

| Field | Offset | Meaning |
|---|---|---|
| `position` | `+0x31c` | point (x, y, z); `position.y` is at `+0x320` |
| `body` | `+0x3d8` | pointer to the body record |
| `quiet` | `+0x6a5`, byte | bit 4 set: skip the region test |
| `floor flag` | `+0x763`, byte | bit 3: (with the shape's bit, 3.5) the threshold is at least 160 |

### 2.3 The body (`body`)

| Field | Offset | Meaning |
|---|---|---|
| `far reach` | `+0x10` | float (or the sentinel: none) |
| `second point` | `+0x18` | point (x, y, z); `second point.y` at `+0x1c` |
| `box` | `+0x48` | three floats (x, y, z): the half-sizes the extent (4.2) reads |
| `shape` | `+0x58` | pointer to the shape record |
| `kind` | `+0x88`, u64 | the actor's kind identifier |
| `region off` | `+0x98`, u32 | bit 22 set: skip the region test |
| `body flags` | `+0x9c`, u16 | bit 6: keep the size record's raw reach (3.4); bit 4: (with `exempt`) the `-250` bonus; bit 12: the default bonus is 50 or 70 (3.5); bits 1 to 3: the extent's form when the shape's bit 0 is set (4.2) |

### 2.4 The shape (`shape`, the body's `+0x58`)

| Field | Offset | Meaning |
|---|---|---|
| `height record` | `+0x00` | pointer, or 0 |
| `shape word` | `+0xbc`, u32 | bit 0: extent form from the body flags (4.2); bit 3: skip the region test; bit 7, bit 8: height scaling (3.2) |
| `shape byte` | `+0xbd`, byte | (the shape word's bits 8 to 15) bit 7: second reach from the size record's other word (3.4); bit 6: the 160 floor (3.5) |
| `size record` | `+0xc8` | pointer, or 0 |
| `row` | `+0xd0`, u32 | the actor's grid row (3.3) |

### 2.5 The size record (`size`, the shape's `+0xc8`)

| Field | Offset | Meaning |
|---|---|---|
| `extent mode` | `+0x80`, i32 | the extent's form (4.2) |
| `base` | `+0x88` | float |
| `alt metric` | `+0x8c`, u32 | a metric index (4.1) |
| `top` | `+0x94` | float |
| `radius` | `+0xa4` | float |
| `raw reach` | `+0xa8` | float (its bits are used too) |
| `metric` | `+0xac`, u32 | a metric index (4.1) |

### 2.6 The height record (`height`, the shape's `+0x00`)

`+0x64`: the height `h`, a float.

### 2.7 Records reached from the game image

The image holds six fixed locations (named in `spatial_walk.h`'s library, read in place):

- `metric table`: 12 u32 metric words (4.1);
- `scale a`, `scale b`: two binary32 factors (3.2);
- `region cell`: the region set's address, or 0;
- `origin cell`: the cell origin's address; the cell origin's `+0xcc` u32 is the `column`;
- `world cell`: the world record's address; the world record's `+0x40` is a pointer to the grid record.

The **grid record**: `+0x50` header pointer, `+0x58` u32 header offset, `+0x5c` byte format, `+0x60` u32 stored
width, `+0x68` u64 width-is-stored marker, `+0x70` pointer to the bitmap (bytes, indexed both ways from it).

The **region set**: `+0xa0` byte `n` selects the row `R = set + 64 n`: `R + 0x50` u32 region flags, `R + 0x20` twelve
floats `m0 .. m11` (three rows of four: `m0 m1 m2 m3`, `m4 .. m7`, `m8 .. m11`).

Any of these records may lie in the image itself (the cell origin often does); such reads are image reads.

## 3. The routine

Steps in order. "Return v" ends the call with result v. Each step lists the fields it reads, each where a path first
needs it; nothing else is read (the read rule, INTERFACE.md, depends on which fields a call reads, not on their order).
Within a step the order of reads matters only where a pointer read decides what is read next.

### 3.0 The early way out

Read `skip`. Bit 0 set: return 0.

### 3.1 The reach and the region test

Read `body`, then `shape`, then `size` (from the shape).

- **Reach.** If `size` is 0: `reach = -1.0` and `metric1 = 0`. Else read `radius`, `raw reach` and `metric`;
  `metric1 = metric`; `reach = radius + raw reach` when `radius >= 0` and `raw reach >= 0` (both ordered), else
  `-1.0`.
- **Region test.** Read `quiet`; if its bit 4 is clear, read `region off`; if its bit 22 is clear, read `shape word`;
  if its bit 3 is clear, read the region cell (image). If all three bits are clear and the cell is not 0: read `kind`
  and run the region test (4.3) with the set, the other actor's `position` and `kind`. If it gives 1: **return 1**.

### 3.2 The height margins

Read `height record`. If it is 0: `up = +0`, `down = +0`. Else read `h` and the `shape word`:

- bit 7 set: `u = h × scale a` **[class]** and `d = h × scale b` **[class]** (both computed);
- else bit 8 set: `u = h × scale b` **[class]** and `d = h × scale a` **[class]** (both computed);
- else `u = d = h`.

Then `up = (u > 0) ? u + 5 : u` and `down = (d > 0) ? d + 5 : d` (sums with 5 as the second operand).

### 3.3 The marked cell

Read the origin cell (image), the cell origin's `column`, and the shape's `row`.

If `row` or `column` has bit 31 set: not marked. Else read the world cell (image), the grid record pointer, then the
width-is-stored marker:

- marker nonzero: read the stored width; `width` = it.
- marker zero: read the `format` byte `f`. The formats whose header carries the width are `f` from 0x20 to 0x3f,
  and 0xc0, 0xc1, 0xc4 and 0xc8. For one of these: read the header pointer `hp` and the header offset `ho`, then the
  u32 `word` at `hp + ho` (the offset zero-extended) and the u16 `magic` at `hp`. `width` is the upper 24 bits of
  `word`; if `magic` is 0x5942 those three bytes are taken in the other order (most significant first). For any other
  format `width = 0`.

`index = width · row + column` in 32-bit wrapping arithmetic, taken as signed. Read the bitmap pointer `bp`; then
the byte at `bp + q` is read in every case, with `q = index / 8` truncated toward zero (a signed byte offset). With
`r = index - 8q` (from -7 to 7), the cell is **marked** when `r >= 0` and bit `r` of that byte is set (a negative `r`
is never marked).

### 3.4 The second reach

**Marked:** read `far reach`. `near = +0` if it is the sentinel, else `far reach`. `pair = false`, `metric2 = 0`.
Go to 3.5.

**Not marked:** (with `size` from 3.1)

- `size` is 0: read `body flags`; if its bit 6 is clear, read `shape byte`. `second = -1.0`, `metric2 = 0`.
- else read `top`, `base`, `raw reach` and `metric` (all four count for the read rule). `sum = top + base`;
  `s = sum` when `top >= 0` and `base >= 0`, else `-1.0`. Read `body flags`.
  - bit 6 set: `second = raw reach`, or `+0` if its bits are the sentinel. `metric2 = metric`.
  - bit 6 clear: read `shape byte`.
    - `shape byte` bit 7 set: read `alt metric`. `second = s` (its bits; `s` is never the sentinel). `metric2 =
      alt metric`.
    - else: `rise = s - base` (the top recovered from the clamped sum), `rise = +0` if `rise < 0`; then
      `rise = rise + raw reach` (`rise` first); `second = +0` if `rise`'s bits are the sentinel, else `rise`.
      `metric2 = metric`.

Then read `far reach`: `far = +0` if it is the sentinel, else `far reach`. `near = +0`. `pair = true`.

### 3.5 The first threshold

If `reach < 0`: **return 0**.

`e1 = extent(reach)` (4.2). Read `body flags` and `exempt`. `t = near + e1`.

**Bonus.** If `exempt` bit 0 and `body flags` bit 4 are both set: `bonus = -250`. Else read `kind`; if it is one of
`SPATIAL_WALK_BONUS_KINDS` the bonus is the matching value of `SPATIAL_WALK_BONUS_VALUES`; else, if `body flags` bit
12 is set, `70` when `kind` is `SPATIAL_WALK_KIND_SEVENTY` and `50` otherwise; else `+0`.

`t = t + bonus`. Read `shape byte`. `thr1 = +0` if `t < 0`, else `t` (a NaN stays). If `shape byte` bit 6 is set,
read the `floor flag`; if its bit 3 is set, `thr1 = 160` when `thr1 < 160`.

### 3.6 The vertical tests

For a recorded point `p` and a reference height `ref.y` (a float field):

- **above**: `up <= 0`, or `p.y <= ref.y + up`;
- **below**: `down <= 0`, or `ref.y - down <= p.y`.

(Each comparison ordered: a NaN makes that comparison false.)

### 3.7 The slots

Six slots are visited in order: slot 0 uses bit 0 of the slot word and points 0 or 1; then slots 2, 3, 4, 5 and 6 use
bit `k` and points `2k` or `2k + 1`. (Bit 1 and points 2 and 3 are never used.) For each slot: read the slot word,
choose the point, read its x field; if it is the sentinel the slot is empty, go to the next; else read its 12 bytes
(`p`).

### 3.8 One reference (`pair` false: the cell was marked)

Thresholds: `thr1` for slot 0, `thr1 + 40` for the later slots (`thr1` first).

For each non-empty slot: `hit = range(p, other's position, metric1, threshold)` (4.1). If `hit` and **above** and
**below** hold for `ref.y = position.y`: **return 0**.

`position.y` is read on the call if and only if some non-empty slot has `hit` true and either `up <= 0` is false, or
**above** holds and `down <= 0` is false (it is then needed by a vertical test).

After the last slot: **return 1**.

### 3.9 Two references (`pair` true)

Before the slots, once, whatever the slots hold (its **[class]** products count even when no slot reaches step 2):
`e2 = extent(second)` (4.2, a second evaluation with the scale `second`). `t2 = e2 + far` (`e2` first);
`t2 = t2 + bonus` (the bonus of 3.5); `thr2 = +0` if `t2 < 0`, else `t2`; then `thr2 = +0` if its bits are the
sentinel.

Thresholds: `thr1` and `thr2` for slot 0; `thr1 + 40` and `thr2 + 40` for the later slots.

For each non-empty slot, with the point `p`:

1. `hit1 = range(p, other's position, metric1, thr1)`. If `hit1` and **above** and **below** hold for `ref.y =
   position.y`: **return 0**.
2. Else `hit2 = range(p, body's second point, metric2, thr2)`. If `hit2` and **above** and **below** hold for `ref.y =
   second point.y`: **return 0**.

Reads: `position.y` as in 3.8 with `hit1`; the second point (in `range`) only on a slot where step 2 runs;
`second point.y` on the call if and only if some slot has `hit2` true and either `up <= 0` is false, or **above**
(for the second point) holds and `down <= 0` is false.

After the last slot: **return 1**.

## 4. The three leaves

### 4.1 The range test `range(p, r, metric index, thr)`

`p` is the recorded point, `r` the address of the reference point. The metric word is `metric table[i]` with
`i = metric index` when it is below 12 (unsigned), else `i = 0`. Read `r.x`. `dx = p.x - r.x`.

| Metric word | Distance `dist` (reads of `r` besides x) | Hit when |
|---|---|---|
| 1 | `dz = p.z - r.z` (z); `dist = fused(dx × dx + dz × dz)` as `dx × dx` then `fused(that + dz × dz)` | `dist <= thr × thr` |
| 10 | `dy = p.y - r.y`, `dz = p.z - r.z` (y, z); `dist = (|dy| + |dx|) + |dz|` | `dist <= thr` |
| 11 | `dz = p.z - r.z` (z); `dist = |dz| + |dx|` | `dist <= thr` |
| 20 | `dy`, `dz` as above (y, z); `dist = largest(|dx|, |dy|, |dz|)` | `dist <= thr` |
| 21 | `dz` (z); `dist = (|dx| > |dz|) ? |dx| : |dz|` | `dist <= thr` |
| any other | `dy`, `dz` (y, z); `dist = fused(fused(dx × dx + dy × dy) + dz × dz)`: `dx × dx`, then `fused(that + dy × dy)`, then `fused(that + dz × dz)` | `dist <= thr × thr` |

`largest(a, b, c)` is `(a > b) ? ((a > c) ? a : c) : ((b > c) ? b : c)`. `thr × thr` is one product. The products and
fused steps here are squares and sums of squares: they never meet the boundary class (1.4). (The absolute values may
leave a NaN's sign flipped or cleared; only whether a value is a NaN matters here.)

### 4.2 The extent `extent(scale)`

Of the body's `box` (x, y, z). Reads the shape's `shape word` (its low byte).

- **Form from the body flags** (`shape word` bit 0 set): read `body flags`; `form = bits 1 to 3`. `form = 1`:
  **length plus**. `form = 0`: **largest plus**. Any other: as the shape's bit 0 were clear.
- **Form from the size record** (bit 0 clear, or the form above was neither 0 nor 1): with `size` from
  3.1: `size` is 0: **largest times**. Else read `extent mode` (signed): 0: **capped times** with cap 100; 1:
  cap 10; 2: cap 2; 3: **largest times**; 4: **length times**; 5: **largest plus**; 6: **length plus**; 7: **sum
  plus**; 8: **scale**; any other value: **largest times**.

With `L = largest(x, y, z)` (4.1's selection: its comparisons read their operands as 1.4 says, flushed under `fz`;
the value selected keeps its raw bits) and
`len = sqrt(fused(fused(x × x + y × y) + z × z))` (`x × x`, then `fused(that + y × y)`, then `fused(that + z × z)`):

| Form | Result | Reads of the box |
|---|---|---|
| largest times | `L × scale` **[class]** | x, y, z |
| capped times | `C × scale` **[class]**, `C = (L > cap) ? cap : L` | x, y, z |
| length times | `len × scale` **[class]** | x, y, z |
| largest plus | `L + scale` | x, y, z |
| length plus | `len + scale` | x, y, z |
| sum plus | `(x + scale) + y` | x, y |
| scale | `scale` unchanged (its bits) | none |

### 4.3 The region test `region(set, v, kind)`

Read `n`, then the region flags `F` of row `R`.

1. `F` bit 21 set and `kind` in `SPATIAL_WALK_KINDS_A`: result 1.
2. Else `F` bit 22 set and `kind` in `SPATIAL_WALK_KINDS_B`: result 1.
3. Else the bits are tested in the order 11, 12, 13, 1, 2, 0, 3; the first one set decides (`m` the row's twelve
   floats, `v` the point):

| Bit | Reads | Result |
|---|---|---|
| 11 | `v.y`, `m0` | `v.y < m0` |
| 12 | `v.y`, `m0` | `v.y > m0` |
| 13 | `v.y`, `m0`, then (if `v.y < m0`) `v.z`, `m1` | `v.y < m0` and `v.z < m1` |
| 1 | see Cylinder | outside: not `inside` |
| 2 | see Cylinder | `inside` |
| 0 | see Box | outside: not `inside` |
| 3 | see Box | `inside` |
| none | nothing | 0 |

Each row of the matrix maps the point:
`a = fused(fused(fused(m3 + m0 × v.x) + m1 × v.y) + m2 × v.z)`,
`b = fused(fused(fused(m7 + m4 × v.x) + m5 × v.y) + m6 × v.z)`,
`c = fused(fused(fused(m11 + m8 × v.x) + m9 × v.y) + m10 × v.z)`. Every fused step here is **[class]**.

- **Cylinder.** Reads `v.x`, `v.y`, `m0 .. m3`, `v.z`, `m8 .. m11`. `a`, `c`, then `q = fused(a × a + c × c)` as
  `a × a` then `fused(that + c × c)` (not in the class). If not `q < 1`: `inside` is false and `b` is not computed.
  Else read `m4 .. m7`, compute `b`; `inside = (b > 0) and (b < 1)`.
- **Box.** Reads `v.x`, `v.y`, `v.z`, `m0 .. m11`. All three rows `a`, `b`, `c` are computed (each fused step a
  **[class]** candidate), then compared: `inside = (|a| <= 0.5) and (|b| <= 0.5) and (|c| <= 0.5)`.

## 5. What the call leaves

The result (0 or 1) is the routine's whole answer. It writes no memory outside its own stack frame (dead at the
return) and leaves the float status as it was as far as main's lift is concerned (the lift raises no cumulative flag;
the Arm's routine may raise Invalid, Inexact, Overflow, Underflow or Input-denormal, which the caller ignores). The
saturation flag is never touched.
