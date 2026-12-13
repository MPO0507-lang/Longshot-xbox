# gen-shaders

Longshot's own shaders compiled with the pinned glslang (a program this runs): the renderer's SPIR-V headers and the built-in mods' screen effects. Nothing compiled is checked in; every path that builds Longshot runs this first. What is compiled, and how, is data: [`gpu/vk/shaders/recipes.toml`](../../../gpu/vk/shaders/recipes.toml).

## Main parts

- [`src/lib.rs`](src/lib.rs): `make` (the sets compiled and written, `gen/shaders/STAMP` after all of them; nothing when `STAMP` is current), `check` (compiled twice, nothing written), `Set`, and the glslang: `pinned`, `pinned_version` (`tools.lock`'s), `on_path`.
- [`src/main.rs`](src/main.rs): the command, `cargo run -q --locked -p gen-shaders -- all --pinned` (`mise run shaders`).

A tree that cannot be written (a read-only checkout: a package manager's store, a packaging container, a sealed test-farm
tree) has its shaders made *beside* it: `--out <folder>`, or `make_into` / `make_for_build` for a build script. The tree
is read as it is, and the outputs, its `STAMP` and the lock go under `<folder>`, which is claimed for that tree by
`gen/shaders/OWNER`. That is enough for a build of the Rust; a game built from such a tree still needs the shaders in the
tree, and its builder says so (`build-compile`'s `gen_shaders`). A tree that already holds current shaders is left alone,
writable or not. Being asked is a folder being offered a new file: a Windows tree whose folders answer yes while its
files are marked read-only is not found this way, and its run fails where it fails without `--out`.

## Used by / uses

Used by `api` (its build script), `longshot-builder from-source` and, as the command, by `mise run shaders`, `dev.py`, the checks and CI. Uses no other crate of ours.

## Tests

```
cargo test -p gen-shaders
```

Unit tests on the repository's recipes and on made-up trees; no glslang is needed. `tests/compile_twice.rs` compiles the real sources (with glslang), and `tests/crt_shaders.rs` checks the CRT ports.
