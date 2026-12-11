# Native spatial

The actor distance walk checks recorded points against a second actor. The C kernel has an AVX2 straight path and
a stepwise path that also covers baseline x86-64. The adapter gates the caller's float mode and guest ranges,
then returns the boolean result. A decline runs the lifted body. The kernel writes no guest memory.

The walk is slower (153.12 against 150.71 ns a pass), left unwired. With the trial row and switch byte off the
same benchmark took 152.01 ns a pass. The game uses the lift because the site table has no spatial row.
The offline harness exercises the direct-call ABI and check mode, which compares the return and preserved state
and keeps the lifted result. The [spatial reference](../../../docs/dev/reference/native-spatial/README.md)
records the measurement, the current kernel's provenance and the proof.

The engine calls `spatial::start` and `spatial::end` to manage the switch and check counters. Run
`cargo test -p spatial` for the game-free crate tests.
