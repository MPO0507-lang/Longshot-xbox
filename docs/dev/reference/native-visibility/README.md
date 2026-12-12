# Native visibility

The `BRIEF*` and `*-as-given*` files stay as given to record what each kernel writer received, and each kit's `SPEC.md` and `INTERFACE.md` are the current reference.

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
