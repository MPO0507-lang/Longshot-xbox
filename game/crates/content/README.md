# content

What mods add to the game's files: the RomFS layers over the host's index, the text layer (MSBT), content packs, archives, patches and behaviour-tree edits. Every format is read from bytes a mod may have made, so each reader checks every offset and refuses with a typed error. No `unsafe`; it reaches the host only through `host-sys`.

## Main parts

- `json` (the tree of a JSON file, read by `strict-json`, and a writer), `byml`, `sarc`, `bars`, `ainb`, `restbl`: the formats.
- `layers`, `read`, `plan`, `merge`, `patch`: the layered files and their edits.
- `text`, `texts`, `textures`, `assets`, `pack`, `archive`.

## Used by / uses

Used by `api`, `longshot-game`, `mod-store` and `modtool`. Uses `host-sys` and `strict-json`.

Only `texts`, `layers`, `merge` and `restbl` reach the host: they are the feature `runtime`, on by default. Without it
the crate is the file formats alone and links no host function, so `longshot-game`'s build script uses it that way (its
UI marks, through `assets::png`): a Windows link stops on the host's functions, which only the game defines.

## Tests

```
cargo test -p content
```

See [content](../../../docs/dev/reference/content.md).
