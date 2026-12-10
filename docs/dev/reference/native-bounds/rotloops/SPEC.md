# The object's bounding sphere: behavioural spec

Once a frame, the game's bounds update walks its list of objects. For each object it refreshes a state word, then
works out the object's bounding sphere from the box, position and scale of the entity the object follows, and a few
reach values the visibility tests after it use, and then walks the list of viewers with that sphere. This kernel is
the sphere part of one object's pass: from the store of the new state word to the first step of the viewer walk. The
code before and after it (the rest of the object's pass, the viewer walk itself) stays translated game code. This
file says what the pass computes precisely enough for identical bits, when it must decline, and what it hands back.
`INTERFACE.md` gives the C interface, `HARNESS.md` how a candidate is checked.

## 0. Conventions

**Numbers.** Every float of the pass is an IEEE binary32 number. Each operation below is one operation with its own
rounding (round to nearest, ties to even), in the order written; no wider intermediate; no fused multiply-add except
where `fma` is written. `fma(a, b, c)` is the exact value of `a * b + c`, rounded once. Comparisons are exact
comparisons of two values. A value "copied" is its 32-bit pattern, unchanged, whatever it is (a NaN, a subnormal).

**Constants.** `0.5`, `10.0`, `1.0` are exact. `M` is the binary32 value with bit pattern `0x3fb33333` (about 1.4).

**Records.** All addresses are 64-bit guest addresses. Fields are little-endian at the byte offsets given; `u32`,
`u64` are unsigned words; `f32` is a binary32 pattern; `u8` a byte. Bit `n` of a field is the bit of value `1 << n`
(bit 0 the lowest).

## 1. Float rules (the game's processor, an Arm, with flush-to-zero on or off)

### 1.1 Flush to zero

With `fz` = 1 (flush-to-zero mode on):

- **Operands.** Every operand of an arithmetic operation and of a comparison that is a nonzero subnormal is replaced by a
  zero of its sign before the operation.
- **Results.** A result whose exact value (before rounding) has a magnitude below `2^-126` is replaced by a zero of
  the exact value's sign. (An exact zero result keeps the sign IEEE gives it: `+0` for `x - x` and for sums of zeros of
  opposite signs.)
- Copies are not operations: a copied subnormal stays as it is.

`fz` is 0 or 1 (the hook passes nothing else). With `fz` = 0 every operation is the plain IEEE operation (subnormal operands and results as IEEE has them).

### 1.2 NaN and infinity

The kernel **must decline** when any operand or any result of an arithmetic operation of sections 3 and 4 (a sum,
difference, product, `fma`, square root) is a NaN or an infinity, except that when a handed-back float is a NaN, the
kernel may decline or answer with exactly the float bits the pass leaves. A square root of a negative number gives
a NaN. Comparisons (section 2.2) and copies may meet NaNs and infinities and follow the rules written there. A copied
NaN in the result also permits a decline. The other required declines still apply.

### 1.3 The flush-to-zero boundary class

Write `N = 2^-126`, the smallest positive normal binary32. With `fz` = 1, when the exact value `v` of a product or of
an `fma` satisfies `N - 2^-150 <= |v| < N`, the Arm gives a zero (1.1), while the code that runs when the kernel
declines (the translated code) rounds first, gets `N` with `v`'s sign, and keeps it. The kernel **must decline** every
call in which one of the operations listed in sections 3 and 4 (products and `fma`s, including those whose value is
not handed back), evaluated on the binary32 operands those formulas give (after 1.1's operand rule), meets this class
with `fz` = 1. How the kernel computes does not matter: the class is a property of those operations. (Sums and differences of binary32 values cannot
meet it: their exact values are multiples of `2^-149`. A square root of a value at or above `N` is above `2^-63`.)
With `fz` = 0 there is no class: both give the IEEE result.

### 1.4 Status flags

The translated code raises no cumulative float status flag, and the kernel reports none. No operation of the pass
saturates.

## 2. The data and when the pass answers

The pass's inputs are the call's values (`INTERFACE.md`): the object `O`, the system record `Y`, the new state word
`state`, the viewer list's end marker `end`, the expected listener method `method`, and `fz`; and these records:

| Record | Field | Offset | Type | Meaning |
|---|---|---|---|---|
| object `O` | `entity` | 0x10 | u64 | the entity `E` the object follows |
| | `owner` | 0x18 | u64 | the owner record `W`, or 0 |
| | `bias` | 0x68 | f32 | a bias value (copied) |
| | `marks` | 0x6c | u32 | the mark word (its bits' meanings are not known; their roles are below) |
| | `link` | 0xa0 | u64 | a link; only "is it zero" matters |
| | `state` | 0xb8 | u64 | the state word (stored by the pass; the kernel takes its value from the call) |
| system `Y` | `first` | 0x8e0 | u64 | the viewer list's first entry |
| | `listener` | 0x950 | u64 | the listener object `L`, or 0 |
| listener `L` | `table` | 0x00 | u64 | its method table `T` |
| table `T` | `method_slot6` | 0x30 | u64 | the method in slot 6, counted from 0 (the offset decides) |
| entity `E` | `kind` | 0x2c | u32 | the entity's kind |
| | `pos` | 0x31c, 0x320, 0x324 | f32 x 3 | position x, y, z |
| | `scale` | 0x34c, 0x350, 0x354 | f32 x 3 | scale x, y, z |
| | `lo` | 0x3b8, 0x3bc, 0x3c0 | f32 x 3 | the box's minimum x, y, z |
| | `hi` | 0x3c4, 0x3c8, 0x3cc | f32 x 3 | the box's maximum x, y, z |
| owner `W` | `settings` | 0x150 | u64 | the settings record `S`, or 0 |
| settings `S` | `factor` | 0x38 | f32 | the size factor |
| | `margin` | 0x78 | f32 | the margin setting (copied) |
| | `hide` | 0xa5 | u8 | bit 0: the object is hidden from this pass |
| | `has_margin` | 0xaf | u8 | bit 0: `margin` is set on this record |
| | `has_hide` | 0xb6 | u8 | bit 0: `hide` is set on this record |
| | `has_factor` | 0xb7 | u8 | bit 0: `factor` is set on this record |

### 2.1 What the pass stores

The pass stores `state` into `O.state` before it reads anything. When a listener is present and its method is the
expected one (2.3, first two conditions hold), it also stores `O.marks` with bit 12 cleared back into `O.marks`
(always, even when bit 12 was already clear); with no listener it neither reads nor stores `O.marks`. The kernel hands
the mark word back with "stored or not"; the hook does the stores.

### 2.2 Empty or not, and `S`

The box is **empty** when `lo.x > hi.x`, or `lo.y > hi.y`, or `lo.z > hi.z` (exact comparisons with 1.1's operand
rule; a comparison with a NaN is false). The game tests x, then y, then z, and stops at the first that holds, so it
reads `hi.y` only when the box is not empty by x, and `hi.z` only when it is empty by neither x nor y (this decides
which pages it touches: INTERFACE.md, "Views"). `S` is `W.settings` when `O.owner` is not 0, else there is none
(`S` = 0).

### 2.3 When the pass answers

The kernel answers only when every condition below holds; when one fails it declines (writes nothing; the translated
code runs the pass). The order in which the kernel tests them changes nothing. "Leave" marks a condition under which
the game itself goes on by another way than this pass; "parent" one under which the game would read a setting through
a parent record, which this kernel does not do. Both are declines.

Always:

1. If `Y.listener` is not 0: `T.method_slot6` equals `method` (leave).
2. If `Y.listener` is not 0: bit 11 of `O.marks` is clear (leave).
3. If `Y.listener` is not 0 and bit 3 of `O.marks` is clear: `E.kind` is 4 (leave).
4. If `S` is not 0: bit 0 of `S.has_margin` is set (parent).
5. `Y.first` is not `end`: the viewer list is not empty (leave).
6. No centre value (section 3) is a NaN (leave).
7. No field the game reads after a store lies on the bytes it stored: no byte of `O.state` is a byte of any field of
   the table above that the pass reads (the copies and fields of `Y`, `L`, `T`, `E`, `W`, `S`, other than `O`'s own
   fields, which cannot overlap it), and, when the mark word is stored, no byte of `O.marks` is a byte of a field read
   after that store (`E`'s fields, `O.owner`, `O.link`, `O.bias`, `W.settings`, `S`'s fields, `Y.first`). Such a read
   would see the stored value (game records do not overlap so; the kernel may decline whenever the spans it reads
   overlap those bytes).
8. The arithmetic meets the nonfinite rules in section 1.2 and never enters the boundary class in section 1.3.

Only when the box is not empty (with an empty box none of these fields or bits is looked at):

9. `O.owner` is not 0 (leave).
10. If `S` is not 0: bit 0 of `S.has_factor` is set (parent).
11. `O.link` is not 0 (leave).
12. If `S` is not 0: bit 0 of `S.has_hide` is set (parent).
13. If `S` is not 0: bit 0 of `S.hide` is clear (leave).
14. Bit 5 of `state` is clear (leave).

The meanings of the mark bits 3, 11 and 12, of kind 4, of the state word's bit 5 and of the link are not known; the
spec states only their roles.

### 2.4 The copies

`bias` is `O.bias`, copied. `margin` is `S.margin`, copied, when `S` is not 0; `+0` when `S` is 0. `first` is
`Y.first`.

## 3. The sphere

### 3.1 Empty box

The centre is `pos`, copied (x, y, z). `radius`, `height_reach` and `ground_reach` are `+0`.

### 3.2 Full box: the centre

`f` is `S.factor` when `S` is not 0, else `1.0`.

With the box sums `sx = lo.x + hi.x`, `sy = lo.y + hi.y`, `sz = lo.z + hi.z`:

| Value | Formula (each operation rounded, in this order) |
|---|---|
| `ox` | `(0.5 * scale.x) * sx` |
| `oy` | `(0.5 * scale.y) * sy` |
| `oz` | `(0.5 * scale.z) * sz` |
| centre | `(ox + pos.x, oy + pos.y, oz + pos.z)` |

(The centre of the scaled box, moved to the entity's position.)

### 3.3 Full box: the radius

| Value | Formula |
|---|---|
| `hx` | `(hi.x - lo.x) * (0.5 * scale.x)` |
| `hz` | `(hi.z - lo.z) * (0.5 * scale.z)` |
| `ground` | `fma(hz, hz, hx * hx)`: `hx * hx` rounded first, then `hz * hz` added with one rounding |
| `height` | `scale.y * (hi.y - lo.y)` |
| `hy` | `height * 0.5` |
| `full` | `fma(hy, hy, ground)` |
| `radius` | `sqrt(full) * f` |

(`hx`, `hy`, `hz` are the half extents of the scaled box; `ground` the square of its half diagonal across x and z.)
The grouping matters: for x and z the scale is halved first and then multiplied by the extent; for y the scaled extent
`height` is formed first (it is also needed for `height_reach`) and then halved. The two groupings give different bits
where a product is subnormal, flushed, in the boundary class or overflows.

### 3.4 Full box: the reaches

| Value | Formula |
|---|---|
| `height_reach` | `height + M` |
| `ground_reach` | `M + f * sqrt(ground)` (the product rounded, then the sum) |

### 3.5 Order and sharing

Only the order of operations on one value matters for its bits; independent values may be computed in any order or
together. Products are commutative here (no NaN is ever produced: 1.2), so `a * b` and `b * a` are the same value.
Every operation listed counts for sections 1.2 and 1.3, also those whose value is not handed back (`sqrt(ground)`,
`ground`, the sums).

## 4. Values from the sphere

On every path that answers:

| Value | Formula |
|---|---|
| `far_reach_sq` | `t * t` with `t = radius + 10.0` |
| `half_height` | `height_reach * 0.5` |

(With an empty box these are `100.0` and `+0`; the operations still follow section 1.)

## 5. What the kernel hands back

When it answers (`INTERFACE.md`): the centre, `radius`, `height_reach`, `ground_reach`, `far_reach_sq`, `half_height`,
`margin`, `bias`, the mark word as stored with "stored or not" (2.1), and `first`. Nothing else: the hook stores the
state word, the mark word and the routine's working copies of these values, and sets what the rest of the routine
reads from them.

## 6. Notes for a fast implementation (consequences of the sections above, not rules)

- **Host arithmetic.** With the host's default float mode (round to nearest, no flush, no denormals-are-zero), a
  binary32 sum, difference, product or square root on the host gives the IEEE value; `fma` needs a hardware fused
  multiply-add (`__builtin_fmaf` with FMA3) or an exact software one. Flush-to-zero (1.1) is then done by hand: zero
  the operands that are subnormal, and a result whose magnitude is below `N` becomes a zero of its sign (a host result
  below `N` means the exact value is below `N`).
- **The class (1.3).** A host product or `fma` whose rounded magnitude is exactly `N` may come from an exact value
  just below `N`. For a product of two binary32 values the binary64 product is exact; for `fma` the binary64 sum of the
  exact product and the addend, with its rounding error (a two-sum), gives the exact value's side of `N`. A rounded
  magnitude other than `N` never belongs to the class.
- **Typical data.** About half the objects have an empty box (often a minimum of the largest binary32 and a maximum of
  its negation). Scales near 1, factors 1, finite data: almost every call answers.
