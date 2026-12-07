# Visibility

## The occlusion stretches (`HOS_NATIVE_VISIBILITY`)

Two stretches of the per-model visibility job (f_8009bb80, on the module worker threads and the main thread) run on
host code where it gives the game's bits exactly, from the engine callbacks of the `visibility.occ*` sites
(`game/sites/sites.toml`; `callbacks()`, installed by `game_core::engine`; `end()` at the game's shutdown):

| Piece | Site (a `jump` from the way in to the way out) | What the kernel answers |
|---|---|---|
| occlusion boxes | `visibility.occBoxes` | the box loop: each box of a part against the culling volume and the occlusion grids, a 6-byte run record for each run of visible boxes |
| frame records | `visibility.occRecords` | the job's 33 per-pass records in its frame set to their starting state |

The kernels are `kernels/vis_occloops.c`, written from the [kit](../../../docs/dev/reference/native-visibility/README.md)
by a separate session. The hooks (`src/occloops.rs`) hand back what the job reads after each way out and nothing else:
the box loop's run records, the cursor after them in the frame and x6 (the frame word the loop leaves); the frame
records' bytes and x8 (the loop's counter, 0). FPSR is left as it is (the lift raises no cumulative flag). The box
loop's kernel runs under the float-mode gate (FPCR at its default but FZ) at MXCSR's default word
(`native_hook::fp::at_default`); the kernel asks for each guest range the loop reads through the hook's resolver, and
every store goes through a check that refuses the game's image. A call the kernel cannot prove exact is declined:
nothing written, the lifted stretch runs.

- `HOS_NATIVE_VISIBILITY=0`: no callback is installed.
- unset or `1`: on. `HOS_AB` may flip it within a run (each call is answered whole or runs lifted whole; nothing is kept
  between calls).
- `check`: the kernel into copies of every byte the stretch can write (made from the call's inputs: the room at the
  cursor for every record the box count allows and the cursor slot; the frame records whole), the lifted stretch for
  real, and both compared at the way out (`visibility.occBoxesEnd`, `visibility.occRecordsEnd`, installed only in check
  mode): the bytes, the registers the job reads after the stretch, FPSR. The first mismatch is logged with its detail.

At the close a `visibility (native)` line counts each piece's calls (native, declined; in check mode also compared,
not compared and mismatches; check mode also logs it every 10 s), and a `visibility declines <piece>` line each gives
the declines by reason.

**Code mods.** A build's ExeFS patch that writes a byte of a stretch's code, or of the box test f_80029240 whose work
the box loop's kernel absorbs, leaves that stretch lifted (`native_hook::Stock`; the reason `code patched`). A patch
that touches a site's signature or guard words stops the build instead, as for any site.

## The box-against-view test (unwired)

The `fake` feature builds the kernel and its hook for the crate's offline tests.

The native box-against-view test is slower (64.40 against 10.53 ns a call, through the production hook), left unwired.
The kernel alone takes 2.74 ns against main's 14.85 ns a call (the kit's paired bench, main's own object at 0ffba5481),
which is what a direct call would cost. The hook timing (2026-12-09, main's base build at 0ffba5481) ran main's lift,
the branch with the site off (10.87 ns) and the release callback through the real site, its site row restored in a
scratch copy, over 320 ordinary cases with FZ set and MXCSR as a game thread has it: each arm the median of five
interleaved trial medians of 28 rounds on one pinned core, total CPU 18 to 41 % (a busy PC). The hook runs the kernel up
to twice for the volume's box and once per plane it reaches, reading each input where the routine reads it (6.73 host
reads a call). The site was removed from the builder table so the lift runs without a site flag check.

This piece is reference material: nothing in the tree calls `box_test_callback` or `end_box_test`, no site table has
a row for the box test, and the game never runs this code. The offline check against the game's own routine runs on each
developer's own dump and is not in this repository. In the repository the crate's unit tests stand in for it: they run
the kernel and the callback on the stand-in host with made-up inputs.

The callback passes the guest's flush-to-zero setting and checks the other FPCR controls and the host float mode. The
kernel is entered as a game thread has MXCSR for the call since #2235: `0x9FC0` (FTZ and DAZ set) while the guest runs
with FZ, `0x1F80` otherwise, any exception flags set. The check takes that word for the call's FZ and declines any other
control word; on the game's threads it passes every call. It keeps the read rule every native hook keeps
(`native-hook`'s README: guest memory only on pages the routine reads on that call), and more: it reads only the guest
bytes the routine reads for that input, at the point the routine is sure to read them. The reproof's audit found 0 bytes
read that the routine does not read. In the routine's order: the box word; when it is set, the volume's minimum corner
and the model's maximum, then the other two corners unless those two cull; the plane count once the volume's box keeps
the model's; the model's box when there are planes; and each plane once every plane before it has kept the box. The
kernel answers each half of the volume's box test first, then each plane as its only plane, in order. Declines leave the
guest context and memory untouched. See the [behavioural kit and
provenance](../../../docs/dev/reference/native-visibility/README.md).

A harness selects the native or check callback before it places the site. Check mode runs the kernel and the lift,
returns the lift's result and reports mismatches. It runs the lift at the routine's address in build e0f3ccfa
(`layout.rs`), so a harness for another build must check that the site resolved there first. Both modes count declines
and report the totals at shutdown.

The kernels are built as GNU C11 with clang at the game's CPU level (the target's baseline when cargo is given none)
with contraction disabled, as `native-build` sets out. Run the game-free tests with
`python -I scripts/dev.py cargo -- test -p visibility`.
