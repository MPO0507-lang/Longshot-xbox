# Native visibility

The `BRIEF*` and `*-as-given*` files stay as given to record what each kernel writer received, and each kit's `SPEC.md` and `INTERFACE.md` are the current reference.

`HOS_NATIVE_VISIBILITY` runs two stretches of the per-model visibility job on host code, where it gives the game's
bits exactly (the [crate](../../../../game/crates/visibility/README.md)):

- the [box loop](occloops/SPEC.md), section 1: each box of a model's part tested against the view's culling volume
  and the occlusion grids, a run record written for each run of visible boxes;
- the [frame records](occloops/SPEC.md), section 2: the job's 33 per-pass records set to their starting state.

Their kit is in [`occloops/`](occloops/): the spec, the [interface](occloops/INTERFACE.md) and the
[implementer's brief](occloops/BRIEF.md); the provenance is below.

The [box-against-view test](box-test/SPEC.md) checks whether a model's world box is visible through the view's culling
volume. The native hook is [unwired](../../../../game/crates/visibility/README.md): this is reference material, and
the game never runs it. The [port notes](box-test/PORT.md) describe what the callers read and how the offline hook
compares with the lift.

## Provenance

The kit came from the November visibility work. The kit writer described the geometry, float operations and observable
result, and prepared an offline check against the game's routine. The November writer's session ID is absent from the
run ledger. Codex Astra session `01a24718-cce4-7e12-a12b-343e003b21f9` clarified the kit text. The [first brief](box-test/BRIEF.md),
[first spec](box-test/SPEC-as-given.md), and [first interface](box-test/INTERFACE-as-given.md) record what Codex Astra
session `01a24666-97ff-7fd0-b60c-92ea6b6d26ae` received for the earlier kernel.

The kit was amended to require a decline at the flush-to-zero rounding boundary. Codex Sol session
`01a2484d-35b4-7ad3-a580-604fe32c5e3c` wrote the earlier C kernel on December 5, 2026, from the [fresh
brief](box-test/BRIEF-fresh.md), [amended spec](box-test/SPEC-as-given-fresh.md), [amended
interface](box-test/INTERFACE-as-given-fresh.md), the header and feedback from the check. The kit's interface then
gained the entry contract a game thread gives since #2235 (MXCSR `0x9FC0` under FZ, `0x1F80` otherwise, any exception
flags set) and an optional decline for calls with a NaN. Two speed passes on December 9, 2026 made the current kernel
from that one: a Codex Sol session, then a Claude Fable session starting from the Sol pass's kernel and its report. Each
was given the current spec, interface and header, the kernel and the check's output, and nothing of the game's code. The
kernel in the crate is the file that passed the kit's full check. The current [spec](box-test/SPEC.md) and
[interface](box-test/INTERFACE.md) also document the hook's FPSR policy. The kernel's `VIS_BOX_BOUNDARY` decline leaves
those calls to the lift. Its header and C source are in
[`game/crates/visibility/kernels/`](../../../../game/crates/visibility/kernels/).

The independent kernel gate found zero mismatches in each of four builds on 20,000 cases per seed across four seeds.
Its Unicorn check runs locally against the developer's dump. `HARNESS.md`, which the spec and the interface name,
describes that local check and stays with the kit, outside this repository. The crate's unit tests use made-up inputs
and a stand-in host, including a deliberately flipped result that check mode detects.

## Provenance of the occlusion stretches

The kit writer, a Claude Opus 5.5 session (a Claude Code subagent of the run's main session), read the game's routine
and wrote the kit: what each stretch computes, the order of its float operations where the bits depend on it, its
cases and declines (`SPEC.md`), the interface by meaning (`INTERFACE.md`, `vis_occloops.h`, and `vis_occ_arm.h`, the
Arm architecture's float rules as helpers), and a pass / fail check against the game's own routine. A separate, clean
Claude Opus 5.5 session reviewed the spec. The kernel was written by a separate Claude Opus 5.5 headless session,
`1fd57748-a407-4ad3-9cef-bd430c7f353b`, which saw only `SPEC.md`, `INTERFACE.md`, the check's description and the two
headers, and the check's output: not the game's code, its disassembly, or an earlier kernel. [`BRIEF.md`](occloops/BRIEF.md)
is the instruction it received. Its kernel, `game/crates/visibility/kernels/vis_occloops.c`, is the file that passed
the independent gate, unchanged.

The check runs the game's routine from the developer's own dump in Unicorn, from each stretch's way in to its way out
at the game's real 64-bit addresses (the data at 64 GB and just below 2^39), FPCR 0 and FZ, and compares every byte
the stretch or the hook writes, the registers the job reads after the stretch, and the declines it requires (a call
out of the stretch, a fault, a record into the game's image, the flush-to-zero boundary). The kernel's gate: 0
mismatches on four seeds of 20,000 cases a stretch, two builds (x86-64-v3 and plain x86-64), and three deliberately
broken kernels caught. The crate's own hooks were then run through the same check in place of the kit's glue: 0
mismatches (the port's numbers are in the pull request). The check and its description (`HARNESS.md`) need a game
dump and stay with the kit, outside this repository; so does the porter's note on where each input lives in the
routine. The crate's unit tests use made-up inputs on the stand-in host, including a planted fault in each kernel that
check mode reports.
