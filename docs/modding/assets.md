# Assets: skins, models and animations

A content mod can give its actors a look of their own: the **images** on a copied actor's model (a skin), a **model** of
its own, and **animations** of its own. Everything the game needs is made on the player's PC, from the mod's own files
and the player's own copy of the game, the first time the game starts with the mod, and kept in `modcache/`: a mod ships
only what its author made (PNG images, glTF sources, the animation files `Longshot.exe mod anim` writes), never a file of the
game or one made from it.

> **Preview, not yet run in the game.** The files are made after the game's own (read on a PC with the game: every
> texture and model writer here re-makes the game's files byte for byte, or renames them leaving every other byte as it
> was), and checked by game-free tests, but no game run has shown a skin, a model or a clip of a mod yet. What a first run
> must confirm is in [docs/dev/reference/assets.md](../dev/reference/assets.md#what-a-game-run-has-to-confirm).

The examples: [red-cucco](examples/red-cucco) (a skin) and [puffed-cucco](examples/puffed-cucco)
(a clip).

## Skins

```ts
import { actor } from "longshot/content";

actor({
  id: "RedCucco",
  from: "Animal_Cucco",
  skin: {
    Mt_Body_Animal_Cucco_Alb: "skins/red_body.png",                          // BC7, in the game texture's colour space
    Mt_Hair_Animal_Cucco_Alb: { file: "skins/red_hair.png", format: "rgba8" },  // not compressed: exact, 4 bytes a pixel
  },
});
```

`skin` is an object of **texture names** of the copied actor's model and **PNG images** of the mod's (at most 32). The
new actor gets a model of its own: a copy of the copied actor's (`Model/<word>_<id>.<its FmdbName>.bfres.zs`, its
ModelInfo's `ModelProjectName` and its ActorInfo row's set to `<word>_<id>`), whose materials name `<word>_<id>_<n>` in
place of each texture the skin gives, and each of those is the mod's image made a texture of the Switch 2's
(`Tex/<word>_<id>_<n>.bntx.zs`: mipmaps down to 1x1, laid out in the Switch 2's tiling). The game's own actor and every
other actor using that model keep their textures: only this copy's references change.

- **The texture names** are the names the model's materials give: `Mt_Body_Animal_Cucco_Alb`, `CmnTex_...` for a shared
  one (a skin of a shared texture renames it only in this model). A name the model does not use: the skin is not made,
  and the log says which. The game's names follow a pattern: `_Alb` the colour, `_Nrm` the normal map, `_Rgh` the
  roughness, `_AO` the ambient occlusion, `_Emm` the glow. Your game's models and textures are its `models` and
  `textures` lists ([`Longshot.exe mod data`](tools.md#data)), made on your PC.
- **The image**: a PNG (any colour type and bit depth, not interlaced), at most 4096 pixels a side; any size, though the
  game texture's own is the one its UVs were painted for. Its alpha is kept.
- **`format`**: `"auto"` (when left out) or `"bc7"`: BC7, compressed as the game's textures are (a quarter of RGBA8), in
  the game texture's colour space (sRGB for colour, linear for data) and its channel order (a normal map's red and green
  stay where the shader reads them); `"rgba8"`: not compressed, exact. Encoding is done once (a 1024x1024 BC7 texture
  takes about a second at the first start), then kept.
- **Not with `model`**, and an actor's id that is also a `content.model`'s id is refused (they would share a name).
- A skin applies to an actor of the mod's own (`actor` or `item`): the game's own actors are changed by a
  [texture pack](textures.md) instead.

## Meshes

```ts
import { actor } from "longshot/content";

actor({
  id: "Crate",
  from: "Land_Kakariko_FlagStone_A_05",               // a model of one shape, in the material the mesh is drawn with
  mesh: "models/crate.glb",                            // your Blender model, exported as glTF
  skin: { Road_Kakariko_Soil_A_Alb: "models/crate.png" }, // its texture, in place of the copied material's
});
```

`mesh` is a **glTF** file of the mod's (`.glb`, or `.gltf` with its buffers inside), put in place of the copied actor's
model's mesh: every triangle of it, its nodes' transforms applied, with its normals, tangents and UVs. The model is
made on the player's PC from their own copy of the copied model (`Model/<word>_<id>.<its FmdbName>.bfres.zs`, as a
skin's), so it keeps that model's **material and shader**: the game draws your mesh with its own lighting, shadows, fog
and upscaler, as one of its own models. The skin's images are its textures (`_Alb` the colour; the copied material's
normal and roughness maps stay unless the skin gives them too).

- **The copied model** has one shape (a static map piece or object: `Land_...`, `Obj_...`); a model of several shapes
  or skinned to bones is refused, and the log says why. Its physics stay the copied actor's.
- **The vertices** are written in the copied model's own layout (its positions as half floats: keep a mesh within
  about 30 m of its origin for millimetre precision). A UV outside 0..1 makes the UV a float one.
- **When the glTF changes** (dev mode), the content stage makes the model again and the map is reloaded; a model that
  grew past the size the game read at its start shows from the next start.
- Not with `model`.

## Models from glTF

```ts
import { actor, item, model } from "longshot/content";

const ember = model({
  id: "Ember",
  gltf: "models/ember.glb",                           // your Blender model, exported as glTF
  from: "Land_Kakariko_FlagStone_A_05",               // the game model whose material it is drawn in
  skin: { Road_Kakariko_Soil_A_Alb: "models/ember.png" },
});
item({ id: "EmberItem", from: "Item_Ore_A", model: ember });   // any actor or item: its behaviour its own, its look the model
```

A **glTF model** is a [mesh](#meshes) whose material comes from another game model than the actor's: `from` names that
model (an actor's name, or a model's `<project>.<fmdb>`), the mesh is put in a copy of it on the player's PC, and the
model is served as `Model/<word>_<id>.<its FmdbName>.bfres.zs`. Every actor or item whose `model` it is draws it, made
once. Its `skin` gives its textures. The mesh is made again when the glTF changes.

```ts
// a wall wearing the game's own wood: no image shipped, the player's copy of the texture drawn
const wall = model({
  id: "Wall",
  gltf: "look/wood-1.glb",
  from: "Land_Kakariko_FlagStone_A_05",
  gameTextures: {
    Road_Kakariko_Soil_A_Alb: "CmnTex_Map_CityPartsWoodA_Alb",
    Road_Kakariko_Soil_A_Nrm: "CmnTex_Map_CityPartsWoodA_Nrm",
    Road_Kakariko_Soil_A_Rgh: "CmnTex_Map_CityPartsWoodA_Rgh",
  },
});
```

- **`gameTextures`** names, for textures of `from`'s material, other textures of the game's that it samples instead
  (`Tex/<name>.bntx.zs` in the player's game; at most 32). Nothing is made or shipped. A texture the player's game lacks
  leaves the model's own there, and the log says so. A map made of the game's textures (a campaign's look) is drawn
  this way: one model a material, its pieces placed as static actors.
- **`color`** (`"#rrggbb"` or `"#rrggbbaa"`) is written in every vertex's colour (`_c0`) where the shape has one. Left
  out, the vertices take the shape's own most common colour. What the colour does is the shape's material's: many of
  the game's materials do not read it as a tint (a Lake Hylia rock's, `Land_LakeHrl_Rock_B_01`, ignores it; the town's
  two-layer walls and roofs read it as the blend of their layers), so a model is not tinted by it unless its
  material is one that is: look in the game. To change a model's colour, wear a game texture of that colour
  (`gameTextures`).
- **`wears`** picks the shape of a `from` with several: the one whose material names that texture. Its other shapes
  are drawn as nothing. Without it, `from` is a model of one shape.
- Any shape, its vertices one buffer: rigid in its bone's space (the maps' pieces), each vertex on one bone (most
  items), or weighted to bones (the letter item). The mesh's vertices take the shape's most common bones and weights, so
  the whole mesh moves as most of the shape does: a shape whose bones the game animates bends nothing of the mesh, it
  moves it whole. Positions and UVs past 8 (metres, tiles)
  make the mesh's positions and UVs 32-bit floats (the game's half floats are 4 mm steps there): a large piece costs
  more memory, nothing else.

## Models

```ts
import { actor, model } from "longshot/content";

const lantern = model({
  id: "Lantern",
  file: "models/lantern.bfres.zs",
  textures: ["models/M37444242_Lantern_Alb.png", { file: "models/M37444242_Lantern_Nrm.png", srgb: false }],
});
actor({ id: "Lamp", from: "Obj_Lamp", model: lantern });
```

A model is **your own** `.bfres.zs` file (BFRES version 10, one model named `<word>_<id>`), served as
`Model/<word>_<id>.<word>_<id>.bfres.zs`. Its textures are your own files named `<word>_<name>`: `.bntx.zs` files
served as they are, or **PNG images**, made BNTX files on the player's PC as the skins' are (`{ file, format: "bc7" |
"rgba8", srgb }`: BC7 and sRGB colour when left out; `srgb: false` for data, as normal maps and masks).

Before an actor uses it, the game's start checks it, and leaves the actor out (the log says why) when:

- it is not a BFRES of version 10, or holds no model or more than one, or its model is named otherwise than its file (the
  game finds the model by its file's name);
- its skeleton has no bones;
- its materials name a texture neither the mod nor the game has.

- **its skeleton lacks a bone the actor uses** (the skeleton check): a bone its animations move (each file its Animation
  component's AnimationResources name: the copied actor's, and yours), its components name (its physics' helper bones,
  the bones things are attached to, its look and foot IK, its locators: every component value under a key with `Bone` in
  it) or its behaviour trees attach to (a tree node's own value under a name with `Bone` in it: `BoneName`,
  `AttachBoneName`, `BindBoneName`), and that the copied actor's own model has. The log names each one: `its skeleton lacks the bones Head, Weapon_R
  that its animations move`. A bone the copied actor's own model lacks too is not counted (the game does without it
  already); when that model is not known (the game keeps it in another form) the check says so and lets the model through.

The same check holds a game model you give an actor ([`modelOf`](content.md#a-game-model)) and a changed game actor's
model ([`changeActor`](content.md#changing-the-games-actors)), but for its textures: the game draws its own models, and
some name textures that are no `Tex/` file (Dark Link's). Such a texture does not leave the actor out: at each start
the log warns of the first one (`its game model ...'s materials name the texture ..., which is no Tex/ file of the
game's`), so look at the actor in the game, and if it is drawn without that texture, the model is not one to give it.
A mod's file served at that model's path is checked as a mod's model is, textures and all. Keep the copied actor's bone names where your model has
the same parts. The bones the copied actor's components name that its own model lacks too are said in the log.

**No tool writes this game's models yet.** The game's models are BFRES 10.4 with data the community's tools do not write
(the mesh programs' per-shape data is one of the open questions); a converter from glTF on the player's PC, built on the
copied actor's own model, is designed in [docs/dev/reference/assets.md](../dev/reference/assets.md#gltf-to-bfres-design)
and not built. Until then `content.model` is for files you can make yourself.

## Animations

```ts
import { actor } from "longshot/content";

actor({
  id: "PuffedCucco",
  from: "Animal_Cucco",
  animations: ["anims/puff.anim.bfres", { file: "anims/extra.anim.bfres", order: "last" }],
});
```

An actor's clips are in **animation files** its Animation component names, in its `AnimationResources`; its animation
state machine plays a clip **by name** (`Wait`, `Move_Walk`, `Jump`...). `animations` puts files of the mod's
(`.anim.bfres`, or `.anim.bfres.zs` already compressed) in that list for the new actor (at most 8; not with a change of
its `Animation` component in `components`, which the list goes into): before the game's (`order: "first"`, when left out) or after them (`"last"`). A clip of
yours named as one the actor plays already can be played in its place, and the actor's other clips stay the game's. Which
of two clips of one name the game plays (the first file's or the last's) is one of the things a game run has to say: try
`"first"`, and `"last"` if yours is not the one played. New names are only played by a state machine that names them,
which is not editable yet ([what is next](#what-is-not-yet)).

The start checks each file (an animation file, inside its bounds) against the actor's model and says, in the log, which
clips it holds and the bones it moves that the model lacks (the game moves the bones it finds by name and leaves the
others).

### Making a clip: glTF and `mod anim`

1. **The skeleton**, from your own game, to animate against: the model's bones, their names and rest poses (the model
   is the copied actor's ModelInfo's `<ModelProjectName>.<FmdbName>`, as `read.component(actor, "ModelInfo")` gives
   them). `Longshot.exe mod skeleton --model <ModelProjectName>.<FmdbName>` ([tools](tools.md#skeleton)) writes it as a
   `.skeleton.gltf`. That file is made of your game's file:
   **never commit or ship it** (`Longshot.exe mod pack` leaves `*.skeleton.gltf` out).
2. **Animate** it in your 3D tool (Blender imports and exports glTF): each animation named as the clip it is (`Wait`),
   moving bones by their names. Keep the skeleton's units and rest pose; translation, rotation and scale are each taken
   where the animation gives them (a bone part it does not animate is left as the skeleton has it). Export glTF 2.0
   (`.glb`, or `.gltf` with its buffers), with float keys.
3. **Write the game's file**:

   ```sh
   Longshot.exe mod anim anims/puff.glb --loop    # anims/puff.anim.bfres: every animation of the glTF, 30 frames a second
   ```

   It holds your curves only (the bones' names and your keys), so it ships with the mod. `--fps` samples at another rate,
   `--loop` marks the clips looping, `--out` names the file, `--name` the name written inside it (the file's name
   without `.anim.bfres` when left out). A clip is at most 1023 frames.

`Longshot.exe mod check` reads the mod's PNGs and glTF files as the game and `anim` take them, and says which would be refused.

## In the fake game

`game.content.outputs` has what the game's start would make of them: a skin's images as `skins/<actor>/<n>.png` and its
`skin-model` and `skin` lines in `packs/<actor>.txt`; a model's PNG texture as `romfs/Tex/<name>.bntx.zs` with `{ from:
"bntx:bc7-srgb:<file>" }`; an animation as `romfs/Model/<word>_<id>_A<n>.anim.bfres.zs` and its place in
`packs/<actor>/AnimationRef.json`. The fake game makes no texture or model: what the files look like in the game is for a
run of it.

## What is not yet

- **New clips with new names** (a state the actor's animation state machine does not have, a command for it): the state
  machine (ASB version 0x41B) is not read or written yet.
- **glTF models** of several materials, skinned models and their animations (a mesh of one material: [Meshes](#meshes)).
- **New skeletons**: a model with bones of its own needs a clip for every state the copied state machine uses.
- Skins and animations of the game's own actors: a mod's own actors only (texture packs replace the game's textures).
  A game actor can be given another game actor's animation files with a [typed patch](files.md#typed-patches-changing-keys-not-whole-files)
  of its Animation component, retargeted, when the skeleton they were made for is beside them
  ([alias](content.md#a-game-file-at-another-path-alias)).
