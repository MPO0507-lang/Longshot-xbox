# Pose evaluator kernels: what they compute

Two pieces of the game's bone-modifier routine, each answered whole or declined whole:

- **the driver-list sum** (sections 3 to 5): a list of curve drivers is evaluated and summed. Each driver reads one
  input of one bone from the character's input cache, puts it through a cubic curve, and adds the result. An input
  that is not in the cache yet is computed first (the *fill*) and stored there.
- **the descendant scan** (section 6): after one bone's local transform is replaced, the bones below it are marked
  and their flags set to "model transform stale".

Everything is little-endian. "Float" is IEEE binary32. Addresses are 64-bit guest addresses. `u8`, `u16`, `u32`,
`u64` are unsigned integers of that many bits, `i16`, `i32`, `i64` signed. Address arithmetic wraps modulo 2^64; a
range that would wrap is not mapped.

`pick(i, n)`, for a signed index `i` of any width and a `u32` count `n`: sign-extend `i` to an `i64`; when its low 32
bits, as a `u32`, are below `n`, the result is that `i64`; otherwise 0 (an index out of range reads element 0).
Wherever an index or an element number is added to an array address, it is sign-extended to 64 bits first.

## 1. Common rules

### 1.1 Float operations

Every float operation below is one IEEE operation, rounded to nearest (ties to even), in the order written.
`fma(a, b, c)` is the fused `a * b + c`, rounded once; `-fma(...)` and a `-` in front of an operand are exact sign
changes. Nothing may be reordered, fused or unfused: `a * b + c` written without `fma` is a product rounded, then a
sum rounded. `sqrt` is the correctly rounded square root. Comparisons are the plain IEEE ones.

### 1.2 The float class, and the declines it decides

The kernel answers a finite-result call only if every float operation the routine performs in sections 3 to 5 is
in this class. Outside the class it declines with `POSE_VALUE`. Include operations whose results go unused (5.3 and
5.4 say where). A call with a NaN in its sum or stored angles may also be declined. If answered, it requires
bit-for-bit agreement on the sum and all stores, including the NaN bits.

1. Every operand of every arithmetic operation, square root, comparison and library call is finite (no NaN, no
   infinity), and every result is finite.
2. When the call runs with flush-to-zero on (`fz` = 1): every operand before input flush is zero or normal (magnitude
   at least `2^-126`), and every result of an arithmetic operation, square root or library call, evaluated with host
   flush disabled, is zero or has magnitude **above** `2^-126`.
3. The first operand of the arc tangent (section 5.4) is zero or has magnitude at least `2^-100`, whatever `fz` is.

A sign change is not an operation. The sum's running total and the three stored angles are results like any other.

Why this is exact. With flush-to-zero off, the console computes exactly these IEEE operations on finite values,
subnormals included, so the host's results are the console's. With flush-to-zero on, the console replaces a subnormal
operand by zero and returns zero for a result that is tiny before rounding; rule 2 excludes both. In particular a
result whose exact magnitude lies in `[2^-126 - 2^-150, 2^-126)` rounds up to magnitude `2^-126` with gradual
underflow. The console flushes it to zero. The translated code can keep the rounded minimum normal in that class,
so the call must decline. With FTZ and DAZ set at entry, a host zero can hide an out-of-class result. A call must
distinguish a zero it can accept from a required decline even when the relevant host exception flag was already set.
Rule 1 avoids depending on the console's choice of NaN for the finite class. Rule 3 keeps the arc tangent's own
quotient far from the tiny range.

Float status: the routine's operations raise only cumulative flags, which the caller treats as already set. The
kernels report none in any case.

### 1.3 Memory

- **Reads are sequential.** The loop reads memory as it goes; a read after one of the loop's own writes sees the
  written bytes. A kernel reads the bytes as they were when the call began (through `range`, INTERFACE.md) and must
  give the same results as the sequential loop: it accounts for its own earlier writes (a later driver of a bone a
  fill has just filled reads the filled values and the set flag).
- **Which bytes are read on which path is part of this spec**, because a kernel may ask only for ranges that begin
  and end on bytes the loop reads on that call (INTERFACE.md, "Reads"). Where a section says a field is read, the
  bytes of that field are read; a field not mentioned on a path is not read on it.
- **The routine's stack.** `stack` is the routine's stack pointer during the loop. The routine's own frame and the
  frames of what it calls occupy `[stack - 4096, stack + 0x2C0)`. If a byte the loop reads or writes on the call lies
  in that region, the kernel declines with `POSE_ALIAS`. A kernel tests the ranges it asks for and the runs it
  returns: one that asks for a wider range than the loop's bytes (INTERFACE.md, "The read rule") declines when that
  range meets the region, which is correct too.
- **Writes.** Sections 5.5 and 6 say exactly which bytes are written. A write the caller cannot store declines the
  call (`POSE_STORE`).

### 1.4 Handles and inherited properties

A **handle** is three fields of an object: a pointer `u64`, an entry pointer `u64` 8 bytes after it, and a generation
`u32` 16 bytes after it. It is *live* when all four hold: the pointer is non-zero; the entry pointer is non-zero; the
`u32` at entry + 0xC equals the handle's generation; the `u64` at entry + 0 is non-zero. For the read rule the tests
are taken in that order: each reads only its own fields, and the first that fails ends the reads. A handle that is
not live leads nowhere.

A **property** of an object is a field with a flag byte. `property(object, flag offset, field offset)`:

1. Read the flag byte. If its bit 0 is set, the property is the object's own field.
2. Otherwise test the object's parent handle, at object + 0x10. Not live: the property is the object's own field.
   Live: the value would come from the parent, found through a table of the game; the kernel declines with
   `POSE_PARENT`.

### 1.5 Segmented lists

A segment is: a `u32` count at +8, a `u64` pointer to an array of 8-byte slots at +0x10, a `u64` next segment at
+0x18 (0: none). The first segment of a list holds the list's **highest** indices.

- `chain_count(segment)`: the `u32` sum, wrapping, of the counts of the segment and of every segment after it (each
  segment's count and next pointer are read).
- `slot(first segment, index)`, `index` an `i64` (a bone number is sign-extended to make it): the segment that holds
  the index is the first one, from the list's first segment on, that has no next segment or whose
  `after = chain_count(next)`, sign-extended from an `i32`, is not above `index`. The slot is at that segment's
  array + 8 * `index` when it has no next segment, else at array + 8 * `u32(index - after)`. Read: the next pointer
  of each segment passed and of the one found, the chains counted, and the found segment's array pointer (not the
  arrays of the segments passed). The element is the `u64` in the slot.

A chain deeper than a kernel is prepared to follow may be declined with `POSE_ROOM` (the reference follows 64).

## 2. Data

### 2.1 The modifier state (`state`)

| Offset | Field |
|---|---|
| +0x08 | `u64` the skeleton (2.2) |
| +0x10 | `u64` an object whose `u64` at +0x150 is the *setup holder* (2.4) |
| +0x20, +0x28 | `u32` count and `u64` array of **modifier entries**, 16 bytes each: `i16` at +0, `u16` at +2, `u16` at +4 (a bone number), `u16` at +6. An entry is *usable* unless its first field is -1 or its second or third is 0xFFFF. Its first 8 bytes taken as one `u64` are its *word* |
| +0x40, +0x48 | `u32` count and `u64` array of **bone records**, 0x44 bytes each: at +0x10 a rotation (4 floats x, y, z, w), at +0x20, +0x2C, +0x38 three axes A, B, C (3 floats each) |
| +0x50, +0x58 | `u32` count and `u64` array of **input cache records**, 0x28 bytes each: nine float inputs at +0x00 to +0x20 |
| +0x60, +0x68 | `u32` count and `u64` array of **cache flag bytes**, one a bone: bit 0 "the angle inputs (+0x00, +0x04, +0x08) are filled", bit 1 "the inputs at +0x0C, +0x10, +0x14 are filled", bit 2 "the inputs at +0x18, +0x1C, +0x20 are filled" |

### 2.2 The skeleton

| Offset | Field |
|---|---|
| +0x08 | `u64` the hierarchy: `u32` id count at +0x08, `u64` array of `u32` ids at +0x10, `i32` bone count at +0x18, `u64` array of 4-byte parent entries at +0x20 (an `i16` parent number first; -1: none) |
| +0x10, +0x18 | `u32` count and `u64` array of **model transforms**, 0x1C bytes each: rotation (4 floats x, y, z, w), then a translation |
| +0x20, +0x28 | `u32` count and `u64` array of **local transforms**, the same layout |
| +0x60, +0x68 | `u32` count and `u64` array of **bone flag bytes**: bit 0 "local transform stale", bit 1 "model transform stale", bit 2 "marked" |
| +0x70 | `u8` "all model transforms current" |

`model_rotation(bone)` and `local_rotation(bone)`, `bone` an `i32`: read the flag count and the flag array pointer,
then the flag byte at index `pick(bone, flag count)`. `model_rotation` tests that byte's bit 1 only,
`local_rotation` its bit 0 only (the other bits do not matter): if the tested bit is set, the skeleton would first
bring the transform up to date, and the kernel declines with `POSE_SKELETON`. Otherwise read that transform array's
count and pointer; the rotation is the first 16 bytes of the element at array + 0x1C * `pick(bone, count)`.

### 2.3 The driver list and its drivers

The **list** object: a link handle at +0x10 (1.4); the first segment (1.5) stored in the object itself, at +0x38 (so
its count is at list + 0x40); a flag byte at +0x6E whose bit 0 says "this is a real list".

A **driver**: parent handle at +0x10; three properties, each stored in the driver itself:

| Property | Flag | Field |
|---|---|---|
| source bone, `i32` | +0x60 | +0x5C |
| input kind, `i32` | +0x61 | +0x58 |
| curve record | +0x62 | +0x38, 0x20 bytes in the driver (not a pointer): `i32` curve kind at driver + 0x40, `u8` float count at driver + 0x48, `u64` keys pointer at driver + 0x50 |

### 2.4 The setup holder and the bones' setup objects

The setup holder: parent handle at +0x10; one property, flag +0xDA, field +0x88: the first segment (stored in the
holder, at +0x88) of a list whose element `b` is bone `b`'s **setup object**. A setup object: parent handle at +0x10; the property *reference entry*
(`i32`, flag +0x8C, field +0x7C) and the property *reference mode* (`i32`, flag +0x91, field +0x6C).

## 3. The driver-list sum

Inputs: `state`, `list`, `count`, `fz` (zero: off; any other value: on), `stack`. Result: the sum (a float), and the
writes of the fills. The routine calls with `count` at least 1; with `count` 0 the result is +0 with nothing read
and nothing written.

`total` starts as +0. For `i` = 0 to `count` - 1, in order. A driver that *contributes +0* has `value` = +0, and
none of the steps between the one that says so and step 8 happens for it (nothing more is read, no fill is done):

1. **The list.** Read the list's flag byte (+0x6E). If bit 0 is clear, test the link handle (+0x10): live means the
   real list is elsewhere, found through a table: decline `POSE_LINK`. Not live: the list is used as it is.
2. **The driver** is element `i` of the list: `slot(list + 0x38, i)`, then the slot's `u64`.
3. **Source.** `source` = the `i32` of the driver's source-bone property. The input-kind property is resolved too
   (1.4: its flag byte is read, and a live parent declines) whether or not step 4 lets the driver through; its value
   is read only in step 5.
4. Read the cache flag count (`state` + 0x60). If `source`, as a `u32`, is not below it, the driver contributes +0.
5. **Kind.** Read `kind`, the value of the input-kind property. The input field and the flag bit it needs:

   | `kind` | 1 | 2 | 0 | 3 | 4 | 5 | 6 | 7 | 8 | any other |
   |---|---|---|---|---|---|---|---|---|---|---|
   | field offset | 0x00 | 0x04 | 0x08 | 0x0C | 0x10 | 0x14 | 0x18 | 0x1C | 0x20 | the driver contributes +0 |
   | flag bit | 0 | 0 | 0 | 1 | 1 | 1 | 2 | 2 | 2 | |

6. **Input.** Read the cache flag array pointer (`state` + 0x68) and the flag byte at index `source` (sign-extended;
   not `pick`). If the needed bit is clear: for bit 0, do the fill of section 5 for bone `source` (it may store the
   three angle inputs and set bit 0, or leave both as they are); for bit 1 or bit 2 the kernel declines with
   `POSE_KIND` (those inputs are filled by other code). Then, whether or not the fill stored anything, read the cache
   count and array pointer (`state` + 0x50, + 0x58); `x` = the float at the field offset of cache record
   `pick(source, cache count)`.
7. **Curve.** Resolve the driver's curve property; read the record's curve kind, float count `n` and keys pointer.
   Curve kind 11 or 10: `value` = the curve of section 4 at `x`. Any other curve kind: decline `POSE_CURVE` (kinds 0, 1 and
   2 divide `x` first and, like every kind but 10 and 11, are evaluated through a function table).
8. `total` = `total` + `value` (one float addition for every driver, also for one that contributes +0).

The result is `total`. The fills' writes, in order, are the call's writes.

A build without a fused multiply-add declines with `POSE_BUILD` a call in which a driver reaches step 6's fill or
step 7 (it answers the calls whose drivers all contribute +0). A kernel that computes every `fma` exactly by other
means may answer such a call instead; the results must be the same bits.

## 4. The curves

A curve is `n` floats at `keys`. Kind 11: keys of 4 floats (position, value, slope in, slope out), `m` = `n` / 4
rounded down. Kind 10: keys of 3 floats (position, value, slope; the slope is both slope in and slope out), `m` =
`n` / 3 rounded down. Call a key's size `K` (16 or 12 bytes) and `end` = `keys` + `K` * `m`.

1. Read the first key's position `p0` (at `keys`). If `x` <= `p0`: read the first key's value and its slope **in**;
   the result is `fma(-(p0 - x), slope, value)`.
2. Otherwise read the last key's position `pl`, at `end` - `K` (when `m` is 0 this is before `keys`: it is read all
   the same). If `x` >= `pl`: read the last key's value and its slope **out**; the result is
   `fma(-(pl - x), slope, value)`.
3. Otherwise the segment is keys `j` - 1 and `j` for the smallest `j` from 1 to `m` with `x` < `pj`, `pj` the
   position of the key at `keys` + `K` * `j`; the positions `p1` up to that `pj` are read (for `j` = `m` that is the
   float at `end`, one past the last key: it is read if the search gets there). If there is no such `j` (so also
   when `m` is 0), the result is +0. Else read the earlier key's position `pa`, value `va` and slope out `ga`, and
   the later key's value `vb` and slope in `gb` (not the later key's slope out), and compute, with `width = pj - pa`
   and `u = (x - pa) / width`:

   - `dbl = u * (u + u)`, `c = u * (u * 3)`, `e = u * (u * -2)`, `sq = u * u`
   - `ha = fma(dbl, u, -c) + 1` (weight of `va`), `hb = fma(e, u, c)` (weight of `vb`)
   - `hc = u + fma(sq, u, -dbl)`, `hd = fma(sq, u, -sq)`
   - result = `fma(gb, width * hd, fma(ga, width * hc, fma(va, ha, vb * hb)))`

Every float read here and `x` are operands (1.2), `p0`, `pl` and each `pj` as operands of the comparisons.

## 5. The fill of a bone's three angle inputs

For bone `b` (an `i32`; `b` as a `u32` is below the cache flag count). It either stores 12 bytes (three floats) into
the bone's cache record and sets bit 0 of its flag byte, or leaves both unchanged (the *no fill* exits).

### 5.1 The reference rotation G

1. The setup holder is the `u64` at (`u64` at `state` + 0x10) + 0x150. Its list property gives a first segment; the
   bone's setup object is element `b` of that list (`slot`, 1.5, with `b` sign-extended as the index).
2. `ref_entry` = the setup's reference entry. Read the entry count (`state` + 0x20). If `ref_entry`, as a `u32`, is
   not below it: no fill. Read the entry array pointer; entry `E` is the one at array + 16 * `ref_entry` (its three
   first fields are read). If `E` is not usable: no fill. `bone` = `E`'s third field as an `i16`.
3. `ref_mode` = the setup's reference mode.
   - `ref_mode` = -1: read the skeleton pointer (`state` + 8); G = `model_rotation(bone)`.
   - `ref_mode` = -2: read the skeleton pointer; G = `local_rotation(bone)`.
   - any other value: read the entry count and array pointer; `F` = entry `pick(ref_mode, entry count)` (its three
     first fields are read). If `F` is not usable: no fill. Read the skeleton pointer. The reference **is the bone's
     parent** when all of these hold: `bone` >= 0; the hierarchy's bone count (an `i32`) is above `bone`; the bone's
     parent number `up` (an `i16`) is not -1; and `F`'s word equals `id` + 2^32 * (`up` as a `u16`), `id` being the
     `u32` at index `pick(up, id count)` of the id array. For the read rule the conditions are taken in that order
     and the reads stop at the first that fails: the hierarchy pointer and its bone count are read when `bone` >= 0;
     the parent array pointer and `up` when the count is above `bone`; the id count, the id array pointer and `id`
     when `up` is not -1. `F`'s word (8 bytes) is read in every case.
     - The reference is the parent: G = `local_rotation(bone)`.
     - It is not: M2 = `model_rotation(third field of F as an i16)`; its *inverse* I (5.2); then M1 =
       `model_rotation(bone)`; U = `I (x) M1` (5.2); `len = sqrt(fma(U.z, U.z, fma(U.y, U.y, fma(U.w, U.w, U.x * U.x))))`;
       if `len` > `0x1.99999ap-44`, G = U with each component multiplied by `1 / len` (one division, then four
       products); otherwise G = U.

Each rotation that `model_rotation` or `local_rotation` names is read (its 16 bytes) on the path that names it.

### 5.2 Quaternion product and inverse

`P (x) Q`, each component one product and three fused steps, innermost first:

- x: `fma(-P.z, Q.y, fma(P.y, Q.z, fma(P.w, Q.x, P.x * Q.w)))`
- y: `fma(P.z, Q.x, fma(P.y, Q.w, fma(P.w, Q.y, -(Q.z * P.x))))`
- z: `fma(P.z, Q.w, fma(-P.y, Q.x, fma(P.w, Q.z, P.x * Q.y)))`
- w: `fma(-P.z, Q.z, fma(-P.y, Q.y, fma(P.w, Q.w, -(Q.x * P.x))))`

The *inverse* of Q: `n = fma(Q.z, Q.z, fma(Q.y, Q.y, fma(Q.w, Q.w, Q.x * Q.x)))`. If `n` <= `2^-23`: (-Q.x, -Q.y,
-Q.z, Q.w). Otherwise, with `inv = 1 / n` (one division): (-(Q.x * inv), -(Q.y * inv), -(Q.z * inv), Q.w * inv).

### 5.3 The rotated axis and the rotation's quaternion

Read the cache and record counts and array pointers (the four fields at `state` + 0x40 to +0x5F). The bone's record
`R` is record `pick(b, record count)`; the output is the first 12 bytes of cache record `pick(b, cache count)`. If
those 12 bytes overlap bytes 0x10 to 0x43 of `R`, decline `POSE_ALIAS`.

Read `R`'s rotation `P` and axis A. `T = P (x) G`. With the doubled components `tx = T.x + T.x`, `ty = T.y + T.y`,
`tw = T.w + T.w`, and the products `xx = T.x * tx`, `yx = T.y * tx`, `yy = T.y * ty`, `zy = T.z * ty`,
`zx = T.z * tx`, `zw = T.z * tw`, `yw = T.y * tw`, `xw = T.x * tw`, `zz = T.z * (T.z + T.z)`, the matrix is

| | column 0 | column 1 | column 2 |
|---|---|---|---|
| row 0 | `(1 - yy) - zz` | `yx - zw` | `zx + yw` |
| row 1 | `yx + zw` | `(1 - xx) - zz` | `zy - xw` |
| row 2 | `zx - yw` | `zy + xw` | `(1 - xx) - yy` |

Call its entries `m00` to `m22` (row, column). The rotated axis before scaling, each one product and two fused steps:

- `wx = fma(m02, A.z, fma(m00, A.x, m01 * A.y))`
- `wy = fma(m12, A.z, fma(m10, A.x, m11 * A.y))`
- `wz = fma(m22, A.z, fma(m20, A.x, m21 * A.y))`

`axis_len = sqrt(fma(wz, wz, fma(wx, wx, wy * wy)))`. If `axis_len` <= `0x1.99999ap-44`, V = (+0, +0, +0);
otherwise, with `scale = 1 / axis_len` (one division), V = (`wx * scale`, `wy * scale`, `wz * scale`).

The rotation's quaternion Q is recovered from the matrix. It is always computed, here, before section 5.4 decides
whether it is used (so its operations count for the class rule on every fill):
`ww = ((m22 + (m00 + m11)) + 1) * 0.25`, `sx = fma(m11 + m22, -0.5, ww)`, `sy = fma(m00 + m22, -0.5, ww)`,
`sz = fma(m00 + m11, -0.5, ww)`. The branch is the largest of `ww`, `sx`, `sy`, `sz` (W, X, Y, Z); of equal largest
ones, the later in that order. Only the chosen branch's operations are performed. With `root` the square root of the
chosen one and `q = 0.25 / root`:

| Branch | Q.x | Q.y | Q.z | Q.w |
|---|---|---|---|---|
| W (`root = sqrt(ww)`) | `(m21 - m12) * q` | `(m02 - m20) * q` | `(m10 - m01) * q` | `root` |
| X (`root = sqrt(sx)`) | `root` | `(m01 + m10) * q` | `(m02 + m20) * q` | `(m21 - m12) * q` |
| Y (`root = sqrt(sy)`) | `(m10 + m01) * q` | `root` | `(m12 + m21) * q` | `(m02 - m20) * q` |
| Z (`root = sqrt(sz)`) | `(m20 + m02) * q` | `(m21 + m12) * q` | `root` | `(m10 - m01) * q` |

### 5.4 The three angles

`h = fma(A.z, V.z, fma(A.x, V.x, A.y * V.y)) + 1`.

If `h` <= `0x1.4p-20`: the three outputs are +0, +0, +0; axes B and C are not read and nothing below is computed.

Otherwise read axes B and C, and:

1. The swing S: `kx = fma(A.y, V.z, -(V.y * A.z))`, `ky = fma(A.z, V.x, -(V.z * A.x))`,
   `kz = fma(A.x, V.y, -(V.x * A.y))`, `sr = sqrt(h + h)`, `si = 1 / sr`;
   S = (`kx * si`, `ky * si`, `kz * si`, `sr * 0.5`) as (x, y, z, w).
   If `h` <= `0x1.86ap-5`: `sl = sqrt(fma(S.z, S.z, fma(S.y, S.y, fma(S.w, S.w, S.x * S.x))))`, and if
   `sl` > `0x1.99999ap-44`, each of S's four components is multiplied by `1 / sl` (one division, then four
   products).
2. First angle: `na = fma(-C.z, V.z, -fma(C.x, V.x, V.y * C.y))`; `angle_a = ta + ta` with `ta = atan2(na, h)`.
3. Second angle: `nb = fma(B.z, V.z, fma(B.x, V.x, B.y * V.y))`; `angle_b = tb + tb` with `tb = atan2(nb, h)`.
4. Twist: W = `inverse(S) (x) Q` (5.2). `c` = W.w, replaced by 1 when W.w > 1, then by -1 when W.w < -1 (both tests
   on W.w). `twist = tc + tc` with `tc = acos(c)`. `side = fma(A.z, W.z, fma(A.x, W.x, W.y * A.y))`; if `side` < 0,
   `twist` changes sign. Then, with `PI = 0x1.921fb6p+1` and `TWO_PI = 0x1.921fb6p+2`:
   - if `twist` < -`PI`: `wrapped = twist + TWO_PI` and `back = wrapped + -TWO_PI` are both computed (both count for
     the class rule); the stored twist is `back` when `wrapped` > `PI`, else `wrapped`;
   - else if `twist` > `PI`: the stored twist is `twist + -TWO_PI`;
   - else the stored twist is `twist`, and neither sum is computed.

`atan2` and `acos` are the two library functions of `pose_libm.h` (`pose_atan2f`, `pose_acosf`): the SDK's
single-precision arc tangent of two arguments and arc cosine, bit for bit. Their operands and results are under the
class rule (1.2); `na` and `nb` are the first operands rule 3 speaks of.

### 5.5 The writes

In this order: the 12 bytes `angle_a`, `angle_b`, the stored twist at the cache record (5.3); then one byte: read
the cache flag count and array pointer (`state` + 0x60, +0x68) and the flag byte at index `pick(b, count)`, and write
it back with bit 0 set (the byte is written even if nothing else in it changes). These 13 bytes are everything a
fill writes. A no-fill exit writes nothing.

## 6. The descendant scan

Inputs: the skeleton (2.2), `first` (an `i64`: the changed bone's number plus one), `count` (a `u32`: the hierarchy's
**id count**, at hierarchy + 0x08, as the routine read it before the scan), `stack`.

**The visits.** The scan visits bones `j` = `first`, `first` + 1, ...: it always visits `first`, and it stops after
the visit for which the low 32 bits of `j` + 1 equal `count`. The number of visits is therefore (`count` - `first`)
modulo 2^32, a zero standing for 2^32. (The routine enters the scan only when `first` is below `count`, both as
`i32`; a kernel follows the rule above whatever it is given.) A kernel declines with `POSE_ROOM` when there are more
than 4096 visits, when `first` is outside the `i32` range, when the flag count is 2^31 or more, or when the flag
bytes used (below) span more than 4096 bytes.

A bone `j`'s flag byte is the one at index `pick(j, flag count)` of the flag array; the flag count and the array
pointer are at skeleton + 0x60 and + 0x68. (For a negative `j` that is index 0.)

**Pass 1, marking.** For each visited `j` in order, when `j` >= 0: read the hierarchy pointer (skeleton + 8) and the
hierarchy's bone count (an `i32`); when that count is above `j`: read the parent array pointer and `j`'s parent number
`up` (an `i16`, at array + 4 * `j`); when `up` is not -1: if the flag byte of bone `up` has bit 2 set, then: if the
flag byte of bone `j` has bit 0 set, the routine would first rebuild that bone's local transform: the kernel declines
with `POSE_SKELETON`; otherwise bit 2 of bone `j`'s flag byte is set (the byte is written). A parent marked earlier in
this pass counts: the pass is sequential.

**Pass 2, clearing.** For each visited `j` in order: if its flag byte has bit 2 set, the byte becomes 2 and the byte
at skeleton + 0x70 becomes 0.

Writes: exactly the flag bytes pass 2 changes to 2 (pass 1 writes no byte that pass 2 does not), and the byte at
skeleton + 0x70 when pass 2 changed at least one.

Reads, for the read rule: skeleton + 0x60 and + 0x68 always; skeleton + 8 and the hierarchy's bone count when some
visited `j` is >= 0; the parent array pointer and the parent numbers of the visited `j` from max(`first`, 0) up to the
smaller of the last visited bone and the bone count less one; the flag bytes of every visited bone (pass 2) and of
every parent that is not -1 (pass 1). Those flag bytes are the *flag bytes used*.

**Aliasing.** The sequential scan would read its own writes as structure if they fell inside what it reads. The
kernel declines with `POSE_ALIAS` when any byte from the lowest to the highest flag byte used (the whole stretch
between them) lies in one of these: skeleton + 0x08 to + 0x0F; skeleton + 0x60 to + 0x70 (the count, the pointer and
the "all current" byte: so a flag stretch that contains the byte at + 0x70 is declined, not simulated); when some
visited `j` is >= 0, hierarchy + 0x18 to + 0x27; the parent entries read, from the first one's first byte to the
last one's second byte. It also declines when the byte at skeleton + 0x70 lies in hierarchy + 0x18 to + 0x27 (same
condition) or in the parent entries read. Flag bytes overlapping one another is not aliasing: it is what `pick`
already describes. The stack rule of 1.3 applies too.
