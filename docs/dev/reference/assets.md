# Assets

How a content mod's skins, models and animations are made into the game's files on the player's PC, and what is known
of those formats. What a mod sees is [Assets](../../modding/assets.md) in the modding docs. Everything is
made from the mod's own files and the player's own game the first time the game starts with the mod, and kept in
`modcache/`: never a file of the game or one made from it in a mod or the repository.

| What | Where |
|---|---|
| Skins and the checks of a mod's model and animations | `game/crates/content/src/assets/mod.rs` |
| Models (BFRES): read, checked, renamed | `game/crates/content/src/assets/bfres.rs` |
| Textures (BNTX), BC7 blocks, a mod's PNG or KTX2 images | `game/crates/content/src/assets/{bntx,bc7,png,ktx2}.rs` |
| A mod's sound made one of the game's streams (BWAV) | `game/crates/content/src/assets/bwav.rs` |
| The output recipes (`bntx:`, `bwav:`, `zs:`; an alias's `game:` is the stage's, `make_copy`) | `game/crates/content/src/assets/recipe.rs`, `game/crates/api/src/loader/stage.rs` |
| A mod's glTF model, drawn by the world layer (not a game file) | `game/crates/content/src/assets/gltf.rs`; [World](world.md#shapes-and-models-in-the-scene) |
| The checks | `cargo test -p content` |

## Skins

The copied actor's model is `Model/<ModelProjectName>.<FmdbName>.bfres.zs` (its ModelInfo component's names). A skinned
actor's model is a copy of it, `Model/<project>.<FmdbName>.bfres`, `project` being its own `<word>_<id>` (its
ModelInfo's ModelProjectName and its ActorInfo row set to it by the content stage), whose materials name `<project>_<n>`
for each texture the skin gives, in place of the game's. `Tex/<project>_<n>.bntx` is the mod's PNG made a BNTX in the
game texture's own colour space and channels, encoded BC7 or left RGBA8; a texture the game has no file of is taken as
sRGB colour. Every other texture and byte of the model is the game's.

## The formats

- **BFRES** (`bfres.rs`): the header `"FRES    "`, version 10.x (the game's are 10.4.0); a string pool (`_STR`) and a
  relocation table (`_RLT`); one model (FMDL) with its skeleton and materials; a material (FMAT, 0xB0 bytes) names its
  textures by an array of string pointers at +0x20, the count at +0xA2; a skeleton (FSKL) its bones (0x58 bytes each,
  the count at +0x38). A rename changes no structure: the new names are strings added to the pool (in the room between
  the pool and the GPU buffers, or before the relocation table, which moves), and the pointers are set to them. Every
  offset is checked before it is read.
- **BNTX** (`bntx.rs`): header version 4.1.1, platform `"Ounc"`, one BRTI, its data in a BRTD at 0x1000, the
  relocation table after it; the texture block-linear in the Switch 2's GOB (the Tegra X1's with the offset bits 5 and 6
  swapped), the block height of a level the first's lowered to its rows. R8G8B8A8 and BC7, unorm or sRGB, are written;
  BC7 by the port of bc7enc (`bc7`).
- **BWAV** (`bwav.rs`): DSP-ADPCM, one or two channels, with a loop; the layout is the one `host/audio_source.h` reads.
  Opus (codec 2, `bwav/opus.rs`), the title's music stream (`Sound/Resource/Stream/Dm_Title_0005.bwav`): 6 channels,
  pans 0 to 5, each its own data (an Opus header chunk `0x80000001`, a data chunk `0x80000004`, then each 20 ms packet
  as a big-endian length, its final range and its bytes), every channel's data the same size (833,170 bytes: 4,930
  packets of about 161 bytes, 64.4 kb/s) at a fixed stride from 0x200 (0xCB6C0). The stream's first second is a
  prefetch in `Sound/Resource/Event_Dm_Title_0005.bars.zs` (a BWAV at 0x700 with the stream's CRC and its channel
  table, the stream's offsets included: 0xCB8C0, 0x196F80... at each channel's +0x30), and the game reads each channel
  on from those offsets: a made stream keeps every channel where the game's is (measured 2026-12-01: six tones, one a
  channel, only the first heard while the channels sat elsewhere).

These were read from the game's own files on a PC with the game; each writer remakes the game's files byte for byte, or
renames them leaving every other byte as it was, as the game-free tests check against vectors with no game data.

## Models and animations of a mod

`content.model` serves a model file the mod brings; the start checks it against the copied actor's model and says in the
log which bones the actor's components name that it lacks. An actor's `animations` puts `.anim.bfres` files of the mod in
its Animation component's `AnimationResources`, before or after the game's; each is checked against the actor's model,
and the log names its clips and the bones it moves that the model lacks. `longshot-mod skeleton` writes a model's bones
as glTF from the player's game, and `longshot-mod anim` writes a glTF's animations as an `.anim.bfres` of the mod's own
curves.

## glTF to BFRES: a mesh in a copied model

The game's models are BFRES 10.4 with data the community's tools do not write (the mesh programs' per-shape data among
it), so no model is written from nothing: a mod's mesh is put **in a copy of a game model**, on the player's PC
(`content::assets::bfres_mesh::replace_mesh_for`: an actor's `mesh`, a glTF `model`). Everything of the copied model
stays (its materials, shader assigns and options, skeleton, per-shape data); only one shape's vertices, indices and
bounds are the mod's: the model's one shape, or the one whose material names the texture `wears` gives.

- **The shape** (FSHP, 0x60 each from FMDL +0x28, FMDL +0x6A their count): +0x18 its meshes (0x38 each), +0x38 its
  boxes, +0x40 its spheres, +0x52 its material, +0x56 its vertex buffer, +0x5A its bone count a vertex (0: rigid, the
  only kind written), +0x5B its meshes' count (LODs). A material (0xB0 each from FMDL +0x38) names its textures at
  +0x20, their count a u8 at +0xA2.
- **The vertex layout is the shape's own** (FVTX +0x08 attributes, 0x10 each: name, format, offset, buffer): each
  attribute is written from the mesh by its name (`_p0` position, `_n0` normal, `_t0` tangent, `_u0` UV, `_c0` the
  model's `color` (`skin-color`) when it has one, anything else, `_c0` without a colour among them, the shape's own
  most common value as written). Formats written: 0x1505 16x4 float, 0x1205 16x2 float, 0x1201 16x2 unorm,
  0x1202 16x2 snorm, 0x0E02 10:10:10:2 snorm, 0x0B01/0x0B02 8x4, 0x1705/0x1805 32-bit floats. A UV past 0..1 makes a
  16x2 unorm UV a 16x2 float one. A position or UV past 8 makes `_p0` 0x1805 and `_u0` 0x1705, the attributes laid out
  again one after the other and the stride (FVTX +0x38's array) theirs: the game's vertex fetch takes the format from
  the attribute, its shaders read floats either way.
- **The memory pool** (header +0xB0 its info: +4 size, +8 offset; +0xA8 its object) grows: what it held stays (the
  other shapes' buffers), then 0x200-aligned a degenerate triangle (three 0 indices), the indices (u16, u32 past
  65,535 vertices) and the vertex buffer, the pool 0x1000-aligned. Everything from the pool's object on (the object,
  then `_RLT`) moves as one, and with it the table's section 2 (grown to the pool's end) and sections 3 to 5, the
  pointers into the object (section 4's entries: the header's +0xA8, FVTX +0x18, each mesh's +0x08), the header's
  table offset and size, and `_STR`'s offset of the next block.
- **The meshes**: the shape's every LOD made the one mesh, one submesh; its boxes and spheres the mesh's. Every other
  shape's meshes draw the degenerate triangle: nothing.
- The copy is then renamed as a skin's (`<word>_<id>.<FmdbName>`): the FMDL keeps the copied model's name, since the
  model dictionary's node is keyed by it. In the same pass a skin's textures are renamed (`<word>_<id>_<k>`, made of
  its images) and a model's `gameTextures` (to other game textures: the game finds each by name, `Tex/<name>.bntx.zs`).

The world layer still draws a glTF as a static mesh of its own (`content::assets::gltf`,
[world layer](world.md#shapes-and-models-in-the-scene)) as a fallback, and `content.model` takes a BFRES file the
author made. Not yet: skinned meshes and their skeletons (a weighted shape's vertices carry bone indices and weights,
and its skeleton the mod's bones).

## What a game run has to confirm

No game run has shown a skin, a model or a clip of a mod yet. A first run should confirm:

- A skinned actor ([red-cucco](../../modding/examples/red-cucco)) draws with the mod's images, the right way
  up and in the right colour space, with BC7 and RGBA8 both.
- A model given with `content.model` draws, and the bones the log names as missing are the ones that do not move.
- A clip of the mod's ([puffed-cucco](../../modding/examples/puffed-cucco)) plays in place of the game's of the
  same name, with `order: "first"` or `"last"` (which of two clips of one name the game plays).
- A replaced music stream plays and loops (also in [Content](content.md#what-a-game-run-has-to-confirm)).
