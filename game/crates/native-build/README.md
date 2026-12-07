# native-build

The native areas' build scripts use this crate to configure their C and C++ kernels.
`use_clang` selects the compiler, and `at_game_level` applies the target CPU level to `cc`.
Run its checks with `cargo test -p native-build`.
