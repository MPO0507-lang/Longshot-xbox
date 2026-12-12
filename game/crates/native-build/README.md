# native-build

Build helpers for native kernels. The proofs depend on the floating-point operation order that clang
preserves around changes to the x86 float environment.

## Main parts

- `use_clang(&mut cc::Build, area)` selects the builder's clang from `LONGSHOT_KERNEL_CLANG`, then the
  compiler Cargo was given if it is clang. Otherwise it uses the game toolchain search order:
  `LONGSHOT_MINGW` on Windows, `LONGSHOT_LLVM`, emsdk, then PATH. It stops on a missing builder clang,
  no available clang or an MSVC target. The choice applies to the kernels' build.
- `at_game_level(&mut cc::Build)` sets `-march` for x86-64 to the last `-Ctarget-cpu` from Cargo's encoded
  Rust flags. Without one it uses the target baseline. A kernel built for a higher level needs its own
  symbol and a CPU check before the call.

## Used by / uses

The physics build script uses this crate as a build dependency. A build-compile test checks that it
agrees with the builder on the `LONGSHOT_KERNEL_CLANG` variable name. Uses `cc`. See the
[Rust store key](../../../docs/dev/reference/build.md#the-games-rust-in-the-store) for caching.

## Tests

```sh
cargo test -p native-build
```
