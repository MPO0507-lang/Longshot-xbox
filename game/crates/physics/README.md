# physics

`physics` provides the host kernels for two whole-function [native sites](../../../docs/dev/reference/hooks.md#native-pieces).
Six more kernels are available for offline checks. The [native physics reference](../../../docs/dev/reference/native-physics/README.md)
lists the pieces, spec kits, exactness checks and timings against main.

## Main parts

- [`kernels/`](kernels) holds one C kernel and interface header per piece. `build.rs` uses [native-build](../native-build/README.md)
  and builds the six unwired kernels and the layout probe with the `fake` feature. The build uses GNU C11,
  `-ffp-contract=off` and `-fno-strict-aliasing`.
- [`kernels/physics_native.c`](kernels/physics_native.c) provides the C adapters for the wired pieces. They apply
  the float and memory gates, call the kernels and mark their writes. The game-free build uses the `fake_native_...` symbols.
- [`src/lib.rs`](src/lib.rs) provides `start()`, `end()`, the shared mode byte `hos_native_physics` and the check
  entry points. `src/layout.rs` holds the supported build's addresses and fields. `src/ffi.rs` declares the kernel interfaces.
- [`src/whole.rs`](src/whole.rs) handles whole-function callbacks. Each piece's module resolves its arguments and
  the regions the routine can write. `src/shadow.rs` provides the private copies used by check mode.
  `src/stats.rs` publishes and logs the check counts and decline reasons.

## Running

| `HOS_NATIVE_PHYSICS` | Wired pieces |
|---|---|
| Unset or `1` (default) | Run the native adapter with lifted fallback on declines |
| `0` | Run the lifted body |
| `check` | Run the kernel on private copies, run the lifted body on live memory, compare and keep the lifted result |

If check mode cannot copy every required region, it runs the lifted body alone. The unwired pieces run lifted
in every mode. `HOS_AB=HOS_NATIVE_PHYSICS=0` flips the plain path within a run.
To check in game, set the switch to `check` and play where bodies collide, such as the child Market. Every
`MISMATCHES` count in the `physics` lines must be zero. The `physics declines` lines at shutdown explain
fallbacks. The fast adapters keep no counts.

## Floating point and guest memory

The float gate accepts default FPCR controls with either value of FZ. The lift leaves the cumulative IEEE
flags alone, so the kernels are given those flags as already set. The body box can raise QC on saturation
and its hook ORs QC into FPSR. Check mode compares FPSR with the lifted result.

The vertex box, world box and relative placement use [`fp::at_default`](../native-hook/src/fp.rs) to enter their
kernels at the control word used in the offline proof, even on threads with FTZ and DAZ set. The EPA box
sets its own working control word. A kernel that writes MXCSR must be in `build.rs`'s `FENV` list
(`-ffp-model=strict`) or use `#pragma STDC FENV_ACCESS ON` as the EPA box does.

The hooks follow the [guest read rules](../native-hook/README.md#reading-guest-memory-in-a-hook). The body box
uses `copy_out` for stream words it may never need and declines if a probe fails. The unwired support callback
declines if `host_sys::info::exefs_overlaps` cannot rule out a patch to its grouping policy.

## Used by / uses

`game-core` calls `start()` at install and `longshot-game` calls `end()` at shutdown. The lift calls the adapters
and check entries. The crate uses `host-sys` for guest memory and services, `game-sites` for the sites and
[`native-hook`](../native-hook/README.md) for the shared hook machinery.

## Tests

```sh
cargo test -p physics
```

The game-free tests compare the wired adapters with their callbacks and exercise switches, guest ranges,
frame and image guards, page marks, float control and declines. They check the C and Rust layouts and verify
that check mode catches planted differences in memory, register results and QC. For site placement, use
`cargo test -p sites` and `longshot-builder dev sites`. The offline and in-game parity results are in the
[native physics reference](../../../docs/dev/reference/native-physics/README.md#exactness).
