# The physics glue's two filing loops: behavioural spec

A routine of the game's physics glue files the world's bodies for the frame. Two loops inside it hold most of its
work, and each is replaced on the host from the iteration it is at to its end (the point where the routine continues
after the loop):

1. **The item walk** (section 1): for one list of entries, decide whether each entry's record is active this frame;
   give an active record a new item from the world's item pool, and file one or two pairs of ids in the world's pair
   list for it; mark an idle record idle.
2. **The pair loop** (section 2): for each element of the world's element list (a pair of bodies), and for each of up
   to eight lanes, file the pair of the two bodies' lane records in the pair list when both are active.

This file says what each loop computes, precisely enough to reproduce every byte it stores; `INTERFACE.md` gives the
C interface; `HARNESS.md` says how a candidate is checked against the game's own routine.

## 0. Conventions

### 0.1 Memory, values and order

- All addresses are 64-bit guest addresses. Every multi-byte value is little-endian. "Word" is 4 bytes, "double word"
  8 bytes, "half word" 2 bytes. Fields are named by their byte offset from a record's address (`+0x28`). A byte, half
  word or word read is zero-extended where it is used as a wider value. An address need not be aligned: an unaligned
  usable range is read and stored like any other.
- Arithmetic on addresses is 64-bit and wraps. Counts, ids and tags are 32-bit; every "plus one" on them wraps at 32
  bits. Where a count is compared with a capacity, the comparison is **signed 32-bit**. Where a 32-bit count is used
  as an index, it is sign-extended to 64 bits first.
- **Order.** A read sees memory as it is at that moment, the loop's own earlier stores included (in the same
  iteration and in earlier ones). The steps below give each read after the stores that come before it and before the
  stores that come after it; that order between reads and stores is the definition, and a kernel reproduces it
  wherever it changes a result. Reads with no store between them may be made in any order, and stores with no read
  between them that touch disjoint bytes may be made in any order (the item's layout in 1.4 is given as a table for
  that reason). A read the steps make only on some condition (the second lane object only when the first is not 0, and
  so on) is made only on that condition: a kernel reads only the bytes the loop reads (INTERFACE.md, "Memory").
- **Stores read back on purpose.** In every call the loops read back some bytes they stored in the same iteration:
  the pool's counts, free-list heads and item tag (each filing and each new item reads the pool's fields that the one
  before it stored), and the item's tag word, read back as the record's id (1.4). These are part of the computation.
  Any other store that lands on bytes the iteration reads after it (a free list that leads back to a node already
  handed out, a free node or item lying over a record, an entry, a lane block, the pool's own fields or the current
  layer, and so on) never happens in the game's data; its result is still defined by the order above, and a kernel
  either reproduces it or stops before that iteration (0.3, `GLUE_WHY_ALIAS`).
- A **store** of a value writes exactly the bytes of its width at its address, also when the bytes already hold that
  value. The bytes a loop stores on a call (each counted once, whatever number of times it is stored) are its *write
  set*; INTERFACE.md requires the kernel's published bytes to be exactly that set, with the final values.

### 0.2 No float arithmetic

Neither loop does a float operation. The float control (flush to zero or not) and the float status are neither read
nor changed: a kernel answers the same way under every float control and reports no float status, and no result can
fall in a flush-to-zero rounding class.

### 0.3 Usable addresses, and where a kernel stops

A guest address range is **usable** when it lies wholly inside the host's guest window, at or above `GLUE_LOW`
(0x10000): `glue_at()` in `glue_loops.h` is the test. Every read and every store the loops make is at a usable range in
any call the game makes. When a step below would read or store at a range that is not usable, the game's routine
faults there. A kernel never touches such a range: it stops *before the iteration* (entry of the walk, element of the
pair loop) that would, having published nothing of that iteration, and the game's own code runs from that iteration
on (INTERFACE.md, "Answers"). Stopping before the first iteration is a decline. A kernel may also stop before an
iteration in which a store lands on bytes the iteration reads after it, other than the reads-back of 0.1
(`GLUE_WHY_ALIAS`); it may not stop for any other reason.

### 0.4 Counts a kernel must decline

The item walk's `count` and the pair loop's `remaining` are between 1 and 2^31 in every call the game makes. For a
count of 0 or above 2^31 a kernel declines the call (`GLUE_DECLINED`, `GLUE_WHY_COUNT`) and touches no memory.

### 0.5 Shared records

**The world** (`owner`): `+0x80` the double word *pool cell*: the address of a double word that holds the pool's
address. The pool's address is found again through the cell each time this spec says "find the pool" (read the
cell's address at `owner + 0x80`, then the pool's address in the cell). `+0x440` the frame counter (word).

**The pool** (`P`):

| Field | Meaning |
|---|---|
| `+0x08` | item count (signed word) |
| `+0x0c` | item capacity (signed word) |
| `+0x10` | the item slot array's address (double word): item slot `k` is the double word at `+8k` |
| `+0x18` | the first free item's address (double word); a free item holds the next free item's address in its first double word |
| `+0x28` | the next item tag (word) |
| `+0x30` | pair count (signed word) |
| `+0x34` | pair capacity (signed word) |
| `+0x38` | the pair slot array's address (double word) |
| `+0x40` | the first free pair node's address (double word); a free node holds the next free node's address in its first double word |

**Pair room.** "The pair list has room" means: with `pc` the pair count (signed word at `P + 0x30`) and `pcap` the
pair capacity (signed word at `P + 0x34`), read at that point, `pc < pcap`.

**Filing a pair** `(first, second)` with the seed word `pair_seed`, once the caller of this step has found the pool
`P` and seen that the pair list has room. `first` and `second` are values the caller holds (not re-read here):
1. `node` = the double word at `P + 0x40` (this read may come before the caller's own reads that follow its room
   test: no store is between them).
2. If `node` is not 0: `next` = the double word at `node`; store `next` at `P + 0x40` (8 bytes).
3. Store `pair_seed` at `node` (8 bytes). (If `node` was 0, this store is at address 0: not usable, 0.3.)
4. Read `pc` and `pcap` again. If `pc < pcap`: read the slot array's address `S` at `P + 0x38`; store `node`
   (8 bytes) at `S + 8 pc`; read the word at `P + 0x30` once more and store it plus one at `P + 0x30`.
5. Store the word `first` at `node` and the word `second` at `node + 4`.

The first double word of the node is thus stored twice (step 3, then step 5); both stores are in the write set (the
same 8 bytes) and the final bytes are `first, second`. Step 3's value matters only when a read between the two stores
sees those bytes.

---

## 1. The item walk (`glue_items`)

### 1.1 Inputs

Values (INTERFACE.md gives each its field): the world `owner`; `entry`, the entry the walk visits next; `count`, the
number of entries it still visits, this one included (unsigned; 0 or above 2^31: decline, 0.4); `slots` and
`slot_stride`
(the list headers of the eight lists sit at `slots + k * slot_stride`, `k = 0..7`, used for the end test); `other_cell`
(the address of a double word holding the paired object's address; the object's id is the word at its `+0x10`);
`self_id`, `idle_id`, `style_default`, `code` (words); `item_seed`, `pair_seed` (double words); `second_pair` (any
nonzero value: file the second pair; 0: not).

**A list entry** (`E`): `+0x08` the next entry's address; `+0x20` its list number (byte); `+0x22` its kind byte;
`+0x28` its record's address.

**A record** (`R`): `+0x10` its id (word); `+0x14` its period (byte); `+0x15` its phase (byte); `+0x16` its style
(byte); `+0x17` its flags (byte: bit 0 "marked", bit 1 "filed this frame"); `+0x20` its group (byte).

**An item** (0x18 bytes, from the pool's free items): all of its bytes are stored (1.4).

### 1.2 The walk

Visit `count` entries, the first being `entry`; after each, the next entry is found by the end test (1.5). The walk
visits exactly `count` entries even when the end test has given 0 (the next visit then reads at `0 + 0x28`: not
usable, 0.3).

### 1.3 One entry: active or idle

1. `R` = the double word at `E + 0x28`. `period` = the byte at `R + 0x14`.
2. `period = 0`: idle. `period = 1`: active. Otherwise read the frame counter `f` (word at `owner + 0x440`), then the
   phase byte `ph` at `R + 0x15`; active when `(f - ph) mod period = 0`, the subtraction 32-bit unsigned and wrapping,
   the remainder unsigned.
3. **Idle:** read the flags byte at `R + 0x17`; store `idle_id` (word) at `R + 0x10`; store the flags with bit 1
   cleared (`flags AND 0xfd`) at `R + 0x17`. Then the end test.

### 1.4 An active entry

1. `kind` = the byte at `E + 0x22`. The item's first half word `h`: `0x8000` when bit 0 of `kind` is set, else
   `0xfffe`; then `h = 0` when bit 1 of `kind` is set.
2. Find the pool (0.5). Read the flags byte `marked` at `R + 0x17` (used in step 4), the item count `ni` (signed word
   at `P + 0x08`) and the item capacity `icap` (signed word at `P + 0x0c`).
3. **Pool full** (`ni >= icap`): no item is made, and the record's id is -1 (as a signed word; all 32 bits set).
4. **A new item** (`ni < icap`):
   1. Read `style` (byte at `R + 0x16`) and `group` (byte at `R + 0x20`). `I` = the first free item, the double word at
      `P + 0x18`; if `I` is not 0, read the double word at `I` and store it at `P + 0x18`.
   2. Store 16 zero bytes at `I`, then `item_seed` (8 bytes) at `I + 0x10`.
   3. Read `ni` and `icap` again. If `ni < icap`: read the item slot array's address `S` (`P + 0x10`), store `I`
      (8 bytes) at `S + 8 ni`, read the word at `P + 0x08` again and store it plus one there.
   4. Store the half word `h` at `I` and the double word `R | 1` (the record's address with bit 0 set) at `I + 8`.
   5. Read the next item tag `t` (word at `P + 0x28`).
   6. Store the rest of the item, in any order among themselves (their bytes are disjoint and nothing is read
      between them):

      | Bytes | Value |
      |---|---|
      | `I + 2`, half word | the low 16 bits of `code` |
      | `I + 4`, byte | 0 |
      | `I + 5`, byte | `s OR 0x20` when bit 0 of `marked` is set, else `s AND NOT 0x20` (low 8 bits), where `s` is `style_default` when `style` is `0xff`, else `style` |
      | `I + 6`, byte | `group` |
      | `I + 0x10`, word | `t` |
      | `I + 0x14`, word | `idle_id` |

      (`I + 7` keeps the zero of step 2, and `I + 8` the value of step 4.)
   7. Read the word at `P + 0x28` again and store it plus one there.
   8. The record's id is the word read back from `I + 0x10` (the tag stored in step 6, unless a store since has
      landed there).
5. Read the flags byte at `R + 0x17` again; store the id (word) at `R + 0x10`; store the flags with bit 1 set
   (`flags OR 2`) at `R + 0x17`.
6. **The first pair.** Find the pool. If the pair list has room (0.5): read the paired object's address `O` (the
   double word at `other_cell`) and its id `oid` (word at `O + 0x10`); file the pair `(oid, id)`.
7. **The second pair**, only when `second_pair` is nonzero: find the pool; if the pair list has room, file the pair
   `(id, self_id)`.

In steps 6 and 7 `id` is the value of step 3 or 4.8, not read again from `R + 0x10`.

### 1.5 The end test

Read the list number `k` (byte at `E + 0x20`) and the next entry's address `nx` (double word at `E + 0x08`). The
list's own header is `L = slots + k * slot_stride` when `k < 8` (the product of two unsigned 32-bit values, 64 bits
wide, added to `slots`), else `L = slots`. The next entry is `0` when `nx = L`, else `nx`.

---

## 2. The pair loop (`glue_pairs`)

### 2.1 Inputs

The world `owner`; `layer_cell`, where the *current layer* is kept (a double word, read again for each element, since
a store of the loop could reach it; its low 32 bits are used); `cell`, the address in the element list of the element
the loop visits next; `remaining`, how many elements it still visits, this one included (0 or above 2^31: decline,
0.4); `layer` (64 bits); `lanes`, the set of lanes visited (bit `j` set: lane `j`, `j` = 0 to 7; bits above 7 are
ignored; the same set for every element); `pair_seed`.

**An element** is the address of a *pair record* (`+0x00` body A's address, `+0x08` body B's address). **A body**
holds four lane blocks of 64 bytes from its `+0x38`: block `b` at `+0x38 + 64b`, eight double words, lane `j`'s
*lane object* address at `+8j` (0: no object in that lane). **A lane object**: `+0x28` its record's address. **A
record**: `+0x10` its id (word), `+0x17` its flags (byte; bit 1: active).

### 2.2 The loop

Visit elements `i = 0 .. remaining - 1`, element `i` being the double word at `cell + 8i`.

### 2.3 One element

1. `e` = the double word at `cell + 8i`. Read body A's address and body B's address (the 16 bytes at `e`). If either
   is 0: next element.
2. Read the current layer (the double word at `layer_cell`). The lane block: `a = A + 0x38`, `b = B + 0x38`; when the
   current layer's low 32 bits are below 4 (unsigned), add `layer * 64` (64-bit, wrapping) to both.
3. For each lane `j` in `lanes`, in increasing order (an empty set visits none, after the reads of steps 1 and 2):
   1. `sa` = the double word at `a + 8j`; 0: next lane. `sb` = the double word at `b + 8j`; 0: next lane.
   2. `ra` = the double word at `sa + 0x28`; the flags byte at `ra + 0x17`; bit 1 clear: next lane.
   3. `rb` = the double word at `sb + 0x28`; the flags byte at `rb + 0x17`; bit 1 clear: next lane.
   4. Find the pool (0.5); if the pair list has no room: next lane.
   5. Read `ida` (word at `ra + 0x10`) and `idb` (word at `rb + 0x10`). File the pair `(ida, idb)` (0.5).

### 2.4 What follows the loops

After either loop the routine reads none of the values the loop worked with: the loops' results are their stores.
