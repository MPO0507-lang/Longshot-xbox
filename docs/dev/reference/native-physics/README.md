# Native physics

The [physics crate](../../../../game/crates/physics/README.md) provides whole-function kernels for the narrow
phase, solver and broadphase. The crate README describes the switch, adapters and game-free tests.

The `BRIEF*` and `*-as-given*` files stay as given to record what each kernel writer received, and each kit's `SPEC.md` and `INTERFACE.md` are the current reference.

## Pieces and kits

| Piece and spec | Game routine | Site | Result |
|---|---|---|---|
| [Vertex box](vbox/SPEC.md) | `f_81746440` | `physics.vertexBox` | A transformed convex vertex set's box, two corners of four singles |
| [World box](worldbox/SPEC.md) | `f_81a040bc`, including `f_8170341c` | Unwired | An oriented box's world-space box, rounded outward |
| [Body box](bodybox/SPEC.md) | `f_817d9d80` and its calls for the three common shape kinds | Unwired | The 192-byte body updated at the solver's last substep, appended stream records and their block headers, and QC on saturation |
| [Contact](contact/SPEC.md) | `f_81779980` | Unwired | A manifold's solver record, the pair cache rows and, on one path, the property record's flag byte |
| [EPA box](epabox/SPEC.md) | `f_8170a4e0` | `physics.epaBox` | The box of the transformed EPA points |
| [Support](support/SPEC.md) | `f_817472e0` | Unwired | A small convex shape's support point in a direction and its label, 16 bytes |
| [Relative placement](relxf/SPEC.md) | `f_817036a0` | Unwired | An 80-byte transform expressed in the other transform's frame |
| [Triangle](triangle/SPEC.md) | `f_80171a90` | Unwired | A mesh face turned into a triangle shape, with vertex, plane and mark arrays, four updated fields and the shape address in x0 |

The wired rows in `game/sites/sites.toml` support build `e0f3ccfa`. Their guards check the instructions that
form the initial bound's address. See [native sites](../hooks.md#native-pieces) for wrapper placement and fallback.

## How the kernels were written

Each kit specifies the data, cases, formulas and operation order where it affects the bits. `INTERFACE.md`
and the C header describe inputs and outputs by meaning. A pass/fail harness runs the game's own routine
under Unicorn on the developer's dump. The specs describe behavior in place of instruction words, register
names or branch layout.

Each kernel writer worked in a separate session from the kit writer, with the kit, header, harness
description and check feedback. Feedback gave pass/fail and, on a mismatch, the case inputs and expected
and actual bytes. The writer had no access to game code, disassembly or the dump. Each linked brief records
the prompts. Where present, the `*-as-given.md` files preserve the world box kit before its flush boundary
amendment and the contact kit before wording edits. Both kernels passed the amended checks.

| Kit | Kit writer and session or run | Kernel writer and brief |
|---|---|---|
| Vertex box | Codex gpt-6.2-astra `01a246c4-8fe9-7df3-97f3-24210a2a33a2` | [Codex gpt-6.2-sol](vbox/BRIEF.md) |
| World box | Codex gpt-6.2-astra `01a24704-1fc1-74d3-beb8-63fde20003e9` | [Codex gpt-6.2-sol](worldbox/BRIEF.md) |
| Body box | Claude Opus `p2-kit-bodybox` | [Codex gpt-6.2-astra](bodybox/BRIEF.md) |
| Contact | Claude Opus `p2-kit-contact` | [Codex gpt-6.2-astra](contact/BRIEF.md) |
| EPA box | Codex gpt-6.2-sol `01a2472b-b584-7331-9f09-44d26c778f5c` | [Codex gpt-6.2-sol](epabox/BRIEF.md), a separate session |
| Support | Codex gpt-6.2-astra `01a246e6-ce20-7a71-bda8-0bc45c306b06` | [Grok 4.7](support/BRIEF.md), then Codex gpt-6.2-astra `supspeed-fresh-astra-1` |
| Relative placement | Codex gpt-6.2-astra `01a24704-ef08-7eb1-9fd9-d856e6f8c693` | [Grok 4.7](relxf/BRIEF.md) |
| Triangle | Claude Opus `p2-kit-triangle` | [Codex gpt-6.2-sol](triangle/BRIEF.md) |

A separate Claude Opus kit writer specified the flush-to-zero decline for the vertex box's products,
world box, body box, support, relative placement and triangle. The original kit writers specified the
vertex box's narrowing decline and the EPA box's boundary. The contact kit keeps answered cases clear
of the boundary.

## Exactness

The caller audit followed the continuations of direct calls, tail transfers and indirect shape dispatch.
It found scratch registers and condition flags dead on return. All 40 triangle callers read the x0 result.
Callers can observe memory writes and callee-saved state. The world box, body box and contact routines have
stack frames. Offline probes followed their callers after return and found no reads of the bytes those frames
left behind. The hooks check for aligned frames inside the guest window and outside the image. They decline
if an input or output overlaps the frame, and check guest ranges and write destinations before storing.

At the flush-to-zero rounding boundary, Arm can flush a value to zero that the lift rounds up to the
smallest normal single. The kits require those calls to decline. With main's `LONGSHOT_FP_NATIVE`
(#2235), the lift can also produce different NaN bits for arithmetic that makes a NaN. Vertex box and
relative placement decline those cases before stores. The offline checks identify the boundary and NaN
cases in the original routines and reject native answers to them.

- **Kernels.** Four seeds of 20,000 cases, with FPCR 0 and FZ, data at 64 GB and just below 2^39,
  and x86-64 and x86-64-v3 builds. There were zero mismatches against Unicorn, and each check caught
  the planted faults. The world box passed the amended boundary check. The support speed pass passed
  all 16 configurations in its exactness gate.
- **Callbacks.** The same case generators and probes ran through `game_sites::Handler` on the stand-in host,
  with seeds 11 and 31, 20,000 cases per setting, both float modes and both placements. There were zero
  mismatches against Unicorn in compared bytes, callee-saved state, the triangle's x0 and FPSR with QC.
  Declined calls left state untouched, and calls that faulted in Unicorn were never answered. The checks
  detected a broken copy of each kernel. This support callback check used the original fresh kernel.
- **In game.** On 2026-12-06, the `native/all` callback build ran all nine areas in check mode in the child Market and
  Kakariko, with zero mismatches in both runs. In the Market the vertex box answered 1,820,327 calls,
  the world box 868,075, the EPA box 49,344 and relative placement 583,126. These were all their calls.
  Kakariko showed the same answer pattern. The body box was off.
- **Contact in game.** The contact callback answered zero of 912,109 Market calls and zero of 240,731
  Kakariko calls. The modifier mask overlapped in 909,641 and 230,724 calls respectively. The other
  2,468 and 10,007 calls had point counts outside 1–4. Contact is unwired.

The offline checks require a local game dump. Linux build and run verification are open.

## CPU time against main

Times are median ns per call. The direct-call and prior callback figures are from four code layouts in the
r1207 production harness against main at `0ffba5481`. All paths used the game thread's MXCSR for each of the
320 cases the prior callback answered. The other measured rows use main's lift with `LONGSHOT_FP_NATIVE`
at `fe0f4577d`. The world box's production hook includes its float guard.

The direct-call figures were measured at this branch's `f6fe0019a`. They predate `84c973716`, which made the wrapper
test for off first and load the switch byte with relaxed atomic loads, so the Direct off column is the earlier
wrapper's.

| Piece and path | Main | Native | Direct off | Prior callback | Disposition |
|---|---:|---:|---:|---:|---|
| Vertex box, direct adapter | 81.36–81.46 | 59.46–59.66 | 82.09–82.27 | 72.05–72.62 (95.81 at one layout) | Wired |
| EPA box, direct adapter | 67.89–68.07 | 48.44–48.49 | 68.26–68.42 | 61.96–62.33 (87.15 at one layout) | Wired |
| World box, production hook | 43.00 | 51.30 | | | Slower, unwired |
| Relative placement, kernel | 25.27 | 35.02 | | | Slower, unwired |
| Triangle, kernel | 20.72 | 41.07 | | | Slower, unwired |
| Support, kernel | 19.74 | 20.07 | | | Slower, unwired |
| Body box | | | | | Guarded stream probes still need timing, unwired |
| Contact | | | | | Timing covered answered fixtures. In-game calls fell back, so contact is unwired |

Earlier body box timings used direct stream reads that could fault on calls the lift completed.
