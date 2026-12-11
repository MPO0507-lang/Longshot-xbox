# Native spatial

The actor distance walk checks a walker's recorded points against a second actor. One C kernel answers the whole
function, including the range, extent and region tests. The AVX2 straight walk uses the stepwise walk when it needs
more information. The stepwise implementation also covers baseline x86-64.

The adapter implements the lift's [native wrapper](../hooks.md#native-pieces) ABI. ExeFS patches or
other edits covering the walk or one of its callees keep it translated. The adapter supplies the image and guest
views, gates the float mode, and writes the walk's boolean return value on success. A decline runs the lifted body.
The kernel has no guest writes. Its caller-visible state is the return value, the preserved registers and FPSR,
which the lift keeps unchanged.

The walk is left unwired. The production site table has no spatial row and the game runs the lift.
The offline harness supplies a trial native row and tests all three switch values. With the row present,
`HOS_NATIVE_SPATIAL=0` runs the lift, unset or `1` tries the adapter, and `check` compares native answers with the
lifted body and keeps that body's state. `HOS_AB` binds the same switch byte. Check mode counts calls, straight and
stepwise answers, declines by reason and mismatches.

## Timing

Medians in ns per pass, interleaving main, byte off and byte on on one pinned core across 2,000 FZ cases.
The adapter answered every case in the agreement audit. Total system CPU stayed below 10% before and through each
retained trial. The branch arm was `7bf884c05` with the trial row present.

| Piece | Main @ `0ffba5481` | Off | On | Trials | CPU range | Decision |
|---|---:|---:|---:|---:|---|---|
| Actor distance walk | 150.71 | 152.01 | 153.12 | 3 | 0.00–5.41% | slower (153.12 against 150.71), left unwired |

## Clean-room provenance

The original kit writer used Claude Opus. Its session ID is not recorded. The spec was reviewed in Claude Opus 5.5 session
`794ec70b-c936-4f33-804f-c6b46c7c639f`. The first clean-room implementation ran in Claude Opus 5.5 session
`cabd0943-57db-4c97-9536-a5aea469ebd3`.

Codex gpt-6.2-sol session `01a25db2-3ef0-78c3-904d-737998b4a263` updated the kit for speed work. The two Codex
gpt-6.2-sol implementer runs were `01a25dbd-39a7-79f0-804a-68d502f18698` and
`01a25dd8-b74c-7673-a257-568bd5fc9616`. The C kernel brought into this crate is from the Claude Fable clean-room
run. Its session ID is not recorded.

The [specification](SPEC.md), [interface](INTERFACE.md), [implementer's brief](BRIEF.md), and
[speed brief](BRIEF-speed.md) record the material used for the implementation. The offline harness and its
inputs stay on the developer's PC.

The Fable kernel passed the independent speed gate in all 16 configurations. The adapter proof covers the port's
separate straight and stepwise success codes.
