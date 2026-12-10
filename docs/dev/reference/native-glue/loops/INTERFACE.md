# Glue loops: the C interface

The candidate is one file, `glue_loops.c`, implementing the two functions of `glue_loops.h` (this folder):

```c
int glue_items(const GlueItemsCall *call, GlueItemsResult *result);   /* SPEC.md section 1 */
int glue_pairs(const GluePairsCall *call, GluePairsResult *result);   /* SPEC.md section 2 */
```

Plain C (gnu11), x86-64, built with `-std=gnu11 -O2 -ffp-contract=off -fno-strict-aliasing -Wall -Wextra -Werror` for
both `-march=x86-64-v3` and `-march=x86-64`, and exact in both. No C++, no other source files, no build files. It may
include `glue_loops.h`, the standard C headers and the intrinsics headers. The game runs the routine on several
threads at once: no writable globals shared between calls.

## Each kernel replaces the rest of one loop

A kernel is called at its loop's head and answers for the rest of the loop: from the entry (element) the loop is at to
its end. What it is given is in its call (the loop's state by meaning, SPEC.md 1.1 and 2.1); what the loop leaves is
its stores, published as the loop goes (below). Nothing else of a loop is read after it (SPEC.md 2.4), so a kernel
returns no values besides its answer and, when it stops part way, how far it got.

## Memory

`call->mem` describes guest memory as the host has it:

- **Reads.** `glue_at(&call->mem, at, n)` (inline in the header, no crossing) is the host pointer of the guest bytes
  `[at, at + n)`, or NULL when they are not all usable (SPEC.md 0.3). Read guest memory only through pointers it
  returned. **The read rule:** on a call, read only bytes the loop reads on that call (a read the loop makes only on
  some condition, only on that condition; SPEC.md 0.1), or at least only bytes on 4 KiB pages the loop reads or writes
  on that call. The check runs each case with only those pages present: any other access faults, and the case fails.
  A read may cover a whole field the loop reads at once (the 16 bytes of a pair record, both words of a count and its
  capacity). The order of reads with no store between them is free. Never write through these pointers.
- **Stores.** `call->mem.publish(call->mem.ctx, runs, count)` writes a list of runs to guest memory at once, in list
  order; later reads see them. One call is one crossing to the host: publish an iteration's stores together (one list
  for the iteration), not store by store. Each run is a guest address, a length of at least 1 and a pointer to the
  bytes; the bytes are read during the call only.
- **What is published** is exactly the loop's write set (SPEC.md 0.1) for the iterations the kernel completes: every
  byte the loop stores, also where the value is unchanged, with the value the loop leaves there; no byte the loop does
  not store, not even with its old value (on the game's worker threads a same-value write can undo another thread's
  change). Runs may overlap or repeat bytes, as long as the bytes the list leaves are the loop's.
- **Seeing your own stores.** Within an iteration the loop reads some bytes after storing them: on purpose in every
  call (the pool's counts, free-list heads and tag, the item's tag read back as the id; SPEC.md 0.1), and in data the
  game never makes, any other overlap. Serve those reads from what the iteration has stored so far, or publish before
  the read; for the second kind only, a kernel may instead stop before the iteration (`GLUE_WHY_ALIAS`). Across
  iterations, reads see what earlier iterations published.

## Answers

| Return | Meaning | What the caller does |
|---|---|---|
| `GLUE_DONE` (1) | the rest of the loop is done and published | continues after the loop |
| `GLUE_PART` (2) | the first `result->done` iterations (at least one, fewer than the call's count) are done and published; nothing of the next one is | runs the game's loop from iteration `done` |
| `GLUE_DECLINED` (0) | nothing published | runs the game's loop from where the kernel was called |

`result->why` says why a kernel stopped. These are the only reasons the check accepts, each only where the table says:

| `why` | Accepted with | Accepted when |
|---|---|---|
| `GLUE_WHY_NONE` | `GLUE_DONE` (and only there) | always |
| `GLUE_WHY_ADDRESS` | `GLUE_PART`, `GLUE_DECLINED` | the next iteration reads or stores at a range that is not usable (SPEC.md 0.3): the game's routine faults in it |
| `GLUE_WHY_ALIAS` | `GLUE_PART`, `GLUE_DECLINED` | the next iteration has a store that lands on bytes it reads after it, other than the reads-back of SPEC.md 0.1 |
| `GLUE_WHY_COUNT` | `GLUE_DECLINED` (required) | the call's count is 0 or above 2^31 (SPEC.md 0.4); with any other count it fails |

An iteration the kernel stops before is one of which nothing was published: the kernel decides to stop before
publishing anything of it. **An ordinary call** is one whose count is between 1 and 2^31, every address it uses is
usable and no store lands on bytes it reads after it other than the reads-back of SPEC.md 0.1: every call the game
makes. A kernel answers every ordinary call `GLUE_DONE`; anything else fails the check.

`result->why` is read on every answer. `result->done` is read only on `GLUE_PART` (at least 1, below the call's count);
the walk's `result->next` too: the entry iteration `done` visits (what the end test of iteration `done - 1` gave). On
`GLUE_DONE` and `GLUE_DECLINED` they are not read. The pair loop needs nothing more: element `done`'s cell is
`call->cell + 8 * done`.

## The two calls

| `GlueItemsCall` | Meaning (SPEC.md 1.1) |
|---|---|
| `owner` | the world |
| `entry` | the entry the walk visits next |
| `count` | how many entries it still visits, this one included |
| `slots`, `slot_stride` | where the eight list headers are, for the end test |
| `other_cell` | the cell holding the paired object's address |
| `self_id`, `idle_id`, `style_default`, `code` | words used as SPEC.md 1.3 and 1.4 say |
| `item_seed`, `pair_seed` | the first values of an item's third double word and of a pair node's first double word |
| `second_pair` | nonzero: file the second pair; 0: not |
| `mem` | as above |

| `GluePairsCall` | Meaning (SPEC.md 2.1) |
|---|---|
| `owner` | the world |
| `layer_cell` | where the current layer is kept (a double word, read again for each element) |
| `cell` | where in the element list the element the loop visits next is |
| `remaining` | how many elements it still visits, this one included |
| `layer` | the layer (selects the lane block while the current layer is below 4) |
| `lanes` | the lanes visited, bit `j` for lane `j` (bits above 7 ignored) |
| `pair_seed` | the first value of a pair node's first double word |
| `mem` | as above |

## Floating-point state at entry

`native_hook::fp::at_game_fz` enters the kernel with MXCSR `0x1F80` when guest FPCR.FZ is clear and `0x9FC0`
when it is set. The calling thread's six sticky exception flags are carried into either word. Every incoming
combination is valid. An ordinary call must be answered whole for every combination.

The loops use integer operations (SPEC.md 0.2). The kernel preserves MXCSR and guest FPSR, including the cumulative
flags and saturation flag QC. A call with a NaN floating-point result may be declined so the translated code can run
it. Any answered NaN must match bit for bit. Both loops publish only integer fields. The check compares all published
bytes bit for bit, including integer fields with NaN bit patterns.
