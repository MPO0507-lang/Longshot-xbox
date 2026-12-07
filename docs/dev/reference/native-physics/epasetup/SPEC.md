# The EPA plane set-up

The collision solver's expanding polytope (EPA) grows by one vertex at a time. When a new vertex has been added and the faces it can see have been taken away, this routine builds the new faces: one for each edge of the horizon (the boundary of the hole), each joining the new vertex to that edge. It finds a slot for every new face in the state's face arrays, links the new faces into a ring and to the faces across the horizon, and computes each new face's plane: its normal, the inverse of the normal's length, the plane's distance from a reference point and an error tolerance. A face whose normal is short gets a second, more careful plane computed in double precision.

`INTERFACE.md` says how a kernel is called, what it hands back and which calls it must answer; `HARNESS.md` says how it is checked.

## 0. Conventions

All fields are little-endian. Offsets are hexadecimal byte offsets from the state's address `S`. A word is a signed 32-bit integer, a half a 16-bit field, a single an IEEE binary32 value, a double an IEEE binary64 value. An array `name[i]` with element size `z` at offset `B` is the element at `S + B + z·i`. Any field may be unaligned.

Integer arithmetic on words wraps modulo 2^32. A half or a byte that the routine stores is the low 16 or 8 bits of the value written below. `INTERFACE.md` limits the indices a kernel must handle to the arrays' own bounds; with those limits no index arithmetic overflows and no array runs into another.

## 1. The state

| Field | Offset | What it is |
|---|---|---|
| `t` | 0x68 | the length threshold: a single (the first four bytes of an eight-byte field; the other four are not used) |
| `P` | 0x90 | the reference point: four singles (x, y, z, w) |
| `Q` | 0xa0 | the snapping offsets: four singles |
| `eps` | 0xb0 | the precision unit: a single |
| `vertex_count` | 0xc0 | a word: the number of vertices, the new one included |
| `vertex[64]` | 0x8d0 | rows of four singles (x, y, z, w), 16 bytes each |
| `first_edge` | 0xcd0 | a word: the horizon's first entry (below) |
| `edge_by_vertex[64]` | 0xcd4 | halves (signed): for a vertex, the horizon entry that follows it |
| `horizon` | 0xd54 | a word `n`: the number of horizon edges, so of new faces |
| `mark` | 0xd58 | a word: the first face slot never used |
| `record[128]` | 0xd60 | face records of 16 bytes: four entries of four bytes |
| `anchor[128]` | 0x1560 | rows of 16 bytes |
| `normal[128]` | 0x1d60 | rows of four singles |
| `inverse_length[128]` | 0x2560 | singles |
| `distance[128]` | 0x2760 | singles |
| `tolerance[128]` | 0x2960 | singles |
| `path[128]` | 0x2b60 | bytes |
| `snapped[128]` | 0x2be0 | rows of four doubles (32 bytes) |
| `residual[128]` | 0x3be0 | rows of four doubles (32 bytes) |
| `head` | 0x4be0 | a word: the first face of the spare list |
| `next[128]` | 0x4be4 | words: the face after a face, in the spare list and in the ring of new faces |
| `spare` | 0x4de4 | a word `k`: the number of spare faces |

**Entries.** Face `f`'s record holds entries 0 to 3 at `record + 16f + 4j`. Entry number `e = 4f + j` names entry `j` of face `f`; its address is `S + 0xd60 + 4e`. An entry's bytes 0 and 1 are its **link** (a half), byte 2 its **vertex** (an unsigned byte, an index into `vertex`), byte 3 is never touched. The entry **after** entry `e` in its face, `after(e)`, keeps `e`'s face and maps its position `j = e mod 4` as 0 → 1, 1 → 2, 2 → 0, 3 → 3.

## 2. Constants

Two constant blocks, read from guest memory on every call (never built into a kernel: the check changes them). Their addresses come in the call (`INTERFACE.md`).

- The **table**: the single `scale` at table + 0x60 and the single `factor` at table + 0xd0. Read by the single-precision plane (section 5.2) only, for every face on that path.
- The **second table**: its address is the eight-byte word in the **table cell**. The single `scale2` at second table + 0x60. Read by the double-precision plane (section 5.3) only, the cell first, for every face on that path.

Each constant is read again for each face that uses it, so a constant lying in bytes an earlier face's stores change would change between faces. `INTERFACE.md`'s class excludes that (the constants lie outside the state).

## 3. Effects, in order

The routine works through the steps below in this order. The order decides the result only where a step writes a field a later step reads: inside `INTERFACE.md`'s class that happens only where a step says so (the `next` words of 3.1 and 3.3, which the later steps read as they then stand). Calls outside the class, where stores could change bytes a later step reads (a horizon entry inside a new face, an index outside its array), are not specified here.

Read `vertex_count`, `n = horizon` and `k = spare`.

### 3.1 The fresh step (when `n = k + 2`)

Two face slots that were never used are taken. With `j = mark` as read:

- `next[j] = j + 1`, `next[j + 1] = j + 2`;
- `mark = j + 2`, `spare = k + 2`.

### 3.2 The retire step (when not the fresh step and `k > n`, as signed words)

Spare faces beyond the `n` needed are retired, from the head of the spare list, until `spare` is no longer greater than `n`. Each round, with `h = head`:

- `normal[h]` = sixteen zero bytes; `distance[h]` = the bits `0xff7fffee` (a very large negative distance, which marks the face as no longer part of the polytope);
- `spare = spare - 1`; `head = next[h]`.

So `k - n` faces are retired and `spare` ends at `n`.

### 3.3 Closing the ring

The `n` faces of the list from `head` become a ring: the `n`-th face is linked back to `head`. When the slot just below `mark` still links to `mark` (the end of the list is the last fresh slot, as it always is right after the fresh step), that slot is taken to be the `n`-th face without walking the list; otherwise the `n`-th face is found by following `n - 1` links from `head`.

Exactly: with `j = mark` and `h = head` as they are now (after 3.1 or 3.2), if `next[j - 1] = j` then `next[j - 1] = h`. Otherwise let `tail = h`, follow `tail = next[tail]` `n - 1` times (no step when `n < 2`), and set `next[tail] = h`.

Then, if `n < 1`, the call is over.

### 3.4 The fan

The new faces are the ring from `head`: with `h = head`, the faces are `f_0 = next[h]`, `f_1 = next[f_0]`, ..., `f_(n-1)`, each read from `next` as it stands after 3.3 (`f_(n-1)` is `h` again when the list closes as the game builds it). The horizon entries are `e_0 = first_edge`, then `e_(i+1) = edge_by_vertex[u_i]` (sign-extended), `u_i` being the vertex of `e_i`: the horizon walks from vertex to vertex. Let `v_new` be the low byte of `vertex_count - 1`.

For each `i` from 0 to `n - 1`, with `f = f_i`, `e = e_i`, `prev` the previous face (`h` for the first), `next_f = next[f]` (read for every face, the last one included) and `v_after` the vertex of `after(e)`:

- face `f`'s entry 0: link = `(prev << 2) | 2`, vertex = `v_new`;
- entry 1: link = `e`, vertex = `v_after`;
- entry 2: link = `next_f << 2`, vertex = `u_i` (the vertex of `e`);
- entry `e`'s link = `(f << 2) | 1` (the face across the horizon points back at entry 1 of the new face);
- then the plane of face `f` (section 5), from its three vertex bytes as just written.

The links are the low 16 bits of these values; entry 3 of the new face and every byte 3 are left alone. (The routine also reads `edge_by_vertex[u_(n-1)]` after the last face; nothing depends on it.)

## 4. Float rules

Round to nearest, ties to even. Default-NaN mode is off and traps are masked. "Flush to zero" is the call's `flush_to_zero`; it governs singles and doubles alike.

- **Flush to zero on.** A subnormal operand of an arithmetic operation, a maximum, a comparison, a square root or a conversion is read as a zero of its own sign (and raises input-denormal). A result whose exact value is nonzero and below the smallest normal in magnitude (tininess judged before rounding) becomes a zero of its sign and raises underflow; that flush adds no inexact. Copies, absolute values and the selection in 5.3 move bits and flush nothing.
- **Flush to zero off.** Subnormal operands are used as they are; tiny results round to subnormals as IEEE 754 says (underflow when tiny and inexact).
- **NaN operands** of a two-operand operation: if either operand is a signalling NaN, the result is the first signalling NaN in the written operand order, quieted (invalid is raised); otherwise the first quiet NaN in operand order, unchanged. A one-operand operation (square root, conversion) returns its NaN quieted. A conversion keeps the sign and the top fraction bits (single to double: the fraction shifted up; double to single: the top 23 bits). The maximum of 5.2 follows the same rule.
- **Invalid with no NaN operand** (zero times infinity, the difference of equal infinities, the sum of opposite infinities, the square root of a value below zero other than −0, 0/0, ∞/∞): the default NaN, positive, quiet bit only (single `0x7fc00000`, double `0x7ff8000000000000`), and invalid.
- **Signs.** A product or quotient takes the exclusive-or of the operands' signs. An exact zero sum of opposite values, and the sum of `+0` and `−0`, is `+0`; the sum of two zeros of the same sign is that zero. A difference `a − b` follows the rules for `a + (−b)`: `x − x = +0`, `(−0) − (+0) = −0`. The square root of `−0` is `−0`. The absolute value clears the sign bit.
- **Comparisons** (the threshold test and the selection in 5.3) are quiet: a NaN operand makes them false and raises invalid only when signalling.
- **Rounding.** Each operation rounds once to its own precision; overflow gives an infinity and raises overflow and inexact. The maximum of two values picks the larger; nothing is rounded.
- **Everything else** is IEEE 754 default behaviour: for example a nonzero, non-NaN value divided by a zero is an infinity with the exclusive-or sign (divide-by-zero), and an infinity times a nonzero finite value is an infinity.

The routine fuses nothing. Grouping and operand order below are the routine's; in `a × b` and `a + b` the left operand is the first. They are stated because they decide the bits: the grouping decides the rounding, the operand order which NaN a result carries (so `E2y × E1z` in 5.1 and `E1z × E2y` in 5.3, or `inv × dot` and `dot × inv`, differ on purpose).

## 5. The plane of a face

Let the face's three vertex bytes be `va, vb, vc` (entries 0, 1, 2) and `A = vertex[va]`, `B = vertex[vb]`, `C = vertex[vc]`, read as rows of four singles. Only their x, y and z take part in arithmetic.

### 5.1 Both paths start alike

- `anchor[f]` = the 16 bytes of `A`, copied as they are.
- Edges, singles: `E1 = B − A`, `E2 = C − A` (per component x, y, z).
- Normal, singles:
  - `Nx = (E1y × E2z) − (E2y × E1z)`
  - `Ny = (E1z × E2x) − (E2z × E1x)`
  - `Nz = (E1x × E2y) − (E2x × E1y)`
- `normal[f]` = `(Nx, Ny, Nz, +0)`.
- Squared length: `L = ((Nx × Nx) + (Ny × Ny)) + (Nz × Nz)`.
- The threshold `t` is read. If `L ≤ t` (the comparison of 4: false when either is a NaN; under flush to zero a subnormal `t` compares as a zero of its sign) the face takes **path 1** (5.3), else **path 0** (5.2).

### 5.2 Path 0: the single-precision plane

- `path[f] = 0`.
- `D = P − A` (singles, x, y, z), and `|D|` its absolute values.
- `r = sqrt(L)`; `inv = scale / r`. `inverse_length[f] = inv`.
- `dot = (Dz × Nz) + ((Dx × Nx) + (Dy × Ny))`; `dist0 = inv × dot`.
- The largest absolute components: `m1 = max(max(|E1x|, |E1y|), |E1z|)`, `m2 = max(max(|E2x|, |E2y|), |E2z|)`, `mD = max(max(|Dx|, |Dy|), |Dz|)`.
- `tol = 2^-23 × (inv × (factor × (mD × (m1 × m2))))`. `tolerance[f] = tol`.
- `distance[f] = dist0 + tol`.

`normal[f]` stays as 5.1 wrote it.

### 5.3 Path 1: the double-precision plane

- `path[f] = 1`.
- The edges `E1`, `E2` as in 5.1 (the same singles), each component widened to a double (exactly).
- Normal, doubles (each product exact, each difference rounded to double):
  - `nx = (E1y × E2z) − (E1z × E2y)`
  - `ny = (E1z × E2x) − (E1x × E2z)`
  - `nz = (E1x × E2y) − (E1y × E2x)`
- Narrowed: `sx, sy, sz` = `nx, ny, nz` rounded to single.
- `L1 = ((sx × sx) + (sy × sy)) + (sz × sz)` (singles); `r1 = sqrt(L1)`; `inv = scale2 / r1`. `inverse_length[f] = inv`.
- Snapped normal, singles, per lane with `s = (sx, sy, sz, +0)`: `g_i = (Q_i + s_i) − Q_i` (all four lanes, the fourth `(Q_w + 0) − Q_w`).
- `snapped[f]` = `(G0, G1, G2, G3)`, the `g_i` widened to doubles.
- `residual[f]` = `(nx − G0, ny − G1, nz − G2, +0 − G3)` (doubles).
- `D = P − A` (singles, x, y, z), widened to doubles `Dx, Dy, Dz`.
- `dot` = `((G2 × Dz) + ((G0 × Dx) + (G1 × Dy))) + ((R2 × Dz) + ((R0 × Dx) + (R1 × Dy)))`, every operation in double, `R` the residual row, then that double rounded to single as section 4 says (to nearest even; overflow to an infinity; under flush to zero a tiny result becomes a zero).
- `dist0 = dot × inv` (single).
- `eps_bound = eps × (eps × (eps × inv))` (singles).
- `tol = eps` if `eps > eps_bound` (the comparison of 4), else `eps_bound`. The chosen value's bits are kept as they are (a subnormal `eps` is not flushed by the choice). `tolerance[f] = tol`.
- `distance[f] = tol + dist0`.
- `normal[f]` is written again: each of its four singles is `G_i + residual_i` (double) rounded to single.

### 5.4 The double-precision values never come near the double underflow

The doubles of 5.3 come from widened singles (multiples of 2^-149, below 2^128 in magnitude) through products, sums and differences, each rounded to double. A product of two widened singles is exact and a multiple of 2^-298; rounding to double never takes a value off the grid of the power of two its exact value is a multiple of; so `nx`, `ny`, `nz` and the residuals are multiples of 2^-298, the products with `D` multiples of 2^-447, and every nonzero double here lies between 2^-447 and 2^400 in magnitude. So doubles never flush, underflow, overflow or round to a subnormal, and flush to zero acts on them only through the singles they come from.

## 6. Required decline at the smallest single normal

Let `N = 2^-126`. Under flush to zero the Arm flushes a single result whose exact value `v` lies in

    N − 2^-150 ≤ |v| < N

to a zero of its sign; Longshot's translated routine rounds first, gets `±N`, and keeps it. A call in which any of the following has an exact value in that interval, under flush to zero, must be declined (`INTERFACE.md`): the product or quotient is computed from its operands after the input flush.

- 5.1: the six products of the normal, the three squares;
- 5.2: the three products of `dot`, `inv` (`scale / r`), `dist0`, the products `m1 × m2`, `mD × (...)`, `factor × (...)`, `inv × (...)` and `2^-23 × (...)`;
- 5.3: the three narrowings `sx, sy, sz`, the three squares, `inv` (`scale2 / r1`), the narrowing of `dot`, `dist0`, the three products of `eps_bound`, the four narrowings of the final normal.

The decline applies even when a later operation would hide the difference. Sums and differences of singles never land in the interval (an exact sum of two singles is a multiple of 2^-149); nor does a square root (its operand is zero or at least N under flush to zero); the doubles never come near it (5.4). With flush to zero off the decline never applies.

## 7. Status flags

The operations above can raise invalid, divide-by-zero, overflow, underflow, inexact and input-denormal on the Arm; nothing saturates, so the saturation flag never changes. Longshot raises no cumulative status flag for the translated code, so the kernel is told every flag is already set and reports none (`INTERFACE.md`). No flag decides a decline.
