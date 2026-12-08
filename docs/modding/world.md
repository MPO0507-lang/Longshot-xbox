# World drawing

> **Preview.** The renderer draws them, and it is tested without the game (the game side's list and its checks, the
> renderer's taking of it and its math, the fake game); not yet seen in a game run. What a run must confirm is at the end
> of this page.

A mod can draw **simple shapes inside the 3D scene**: lines, the outline of a box, a ring on the ground, billboards (a
picture or a line of text standing at a point and always facing the camera), and **its own glTF models**
([Models](#models)). The renderer draws them after the upscaler
(models into the scene before it, with the game's own upscaler: the upscale then smooths their borders as the game's own)
and before the game's HUD, and each pixel is tested against the scene's own depth, so a wall in front of a shape hides it
(or dims it). Debug drawing (hitboxes, triggers, paths), markers over a place or an actor, range rings. This is
`gfx.world` of `longshot/gfx` (the Modding API spec's 10.1), with the permission `gfx.world`.

```js
import gfx from "longshot/gfx";

using ring = gfx.world.circle(link.position, 1.8, { color: "#40c0ff", occlude: "fade" });   // a handle: moved, released
const box = gfx.world.box({ x: -0.6, y: 0, z: -0.6 }, { x: 0.6, y: 1.4, z: 0.6 }, { color: "#ff5040" });
box.follow(enemy.actor);                     // its points are offsets from the actor; the game moves it every frame
const tag = gfx.world.billboard(at, { text: "Chest", size: 0.3, background: "#00000099" });
tag.setText("Opened");
ring.moveTo(link.position);
```

The example mod [debug-hitboxes](examples/debug-hitboxes) is all of this, with its tests.

## Shapes

| Make | Draws | Primitives |
|---|---|---|
| `gfx.world.line(from, to, style?)` | A line between two points, `style.width` pixels wide at any distance | 1 |
| `gfx.world.box(min, max, style?)` | The 12 edges of a box along the world's axes | 12 |
| `gfx.world.circle(center, radius, style?)` | A ring lying flat (across x and z) around `center` | 48 |
| `gfx.world.billboard(at, options?)` | An image, a text or a square, standing on `at` and facing the camera | 1; a text 1 a byte, and 1 for its background |

Points are `{ x, y, z }` in metres, the game's own axes (as `player.state().position` and `actors` give them).

Each returns a **`WorldShape`**, drawn from the next frame until it is released (`release()`, a `using` block's end) or the
mod stops. Its methods change it from the next frame:

- `moveTo(at)`: a circle's centre or a billboard's point; a line's `from` or a box's `min`, the rest following.
- `setPoints(a, b)`: a line's two ends or a box's two corners.
- `setStyle(style)`: the fields given, the others as they were.
- `setText(text)`: a text billboard's text.
- `follow(actor)`, `unfollow()`: while it follows, its points are **offsets from the actor's position**, and the game moves
  it every frame with no script running. Before the actor is seen, and once it is gone, the shape is not drawn.
- `setVisible(visible)`: hidden, it is not drawn but keeps its place in the limits.

Nothing is sent to the renderer unless something changed: the host makes the frame's list only on a change, while a shape
follows an actor, or when an image becomes ready.

## Models

A mod's own 3D model, a glTF 2.0 file of its folder (`.glb`, or `.gltf` with its `.bin` and images beside it), drawn in
the scene: a hat on Link, a marker over a chest, a co-op player's stand-in, a preview.

```js
import gfx from "longshot/gfx";
import actors from "longshot/actors";

const hat = await gfx.model("models/hat.glb");                  // read off the game's thread; a Model handle
const link = actors.list({ type: "Player" })[0];
using worn = gfx.world.model(hat, { x: 0, y: 1.6, z: 0 }, { scale: 0.9 });
worn.follow(link.actor);                                         // moves and turns with Link: at is from his place
const spinner = gfx.world.model(hat, { x: 10, y: 2, z: -4 }, { yaw: 45, color: "#ffd700" });
spinner.setRotation({ yaw: 90, pitch: 0, roll: 0 });
```

`gfx.model(path)` reads the file and the files it names (they must be beside it, inside the mod's folder) and settles
with a **`Model`** once it is read and checked, or is rejected saying why: `ArgumentError` for a file that is not glTF,
that requires an extension, or that breaks a limit inside it; `NotFoundError` for a missing one. `model.info()` gives its
triangles, vertices, textures, bytes and bounds; `model.release()` lets it go (the shapes drawing it keep it).

`gfx.world.model(model, at, options?)` draws it with its origin at `at` as a **`WorldShape`**, as often as the mod
likes. (The Modding API spec's 10.1 sketches `world.model(hat, { at, rotation, scale })` with `{ attach: actor }`: an
options record cannot carry a point, a rotation or an actor, so it takes the shape `billboard(at, options)` has, the
rotation as `yaw`, `pitch` and `roll`, and attaching as `follow(actor)`.) `ModelOptions`:

| Field | What | Default |
|---|---|---|
| `yaw`, `pitch`, `roll` | Degrees, as an actor's rotation: its own +z forward and +y up turned | 0 |
| `scale` | Its own metres times this: 0.001 to 1,000 | 1 |
| `color` | A tint its colours are multiplied by, `#rrggbb` or `#rrggbbaa` (the alpha its opacity) | white |
| `occlude`, `maxDistance`, `fade` | As a shape's style | `"hide"`, 60, a fifth |

A model's shape takes `moveTo(at)`, `setRotation({ yaw, pitch, roll })`, `setScale(scale)`, `setStyle` (its `color`,
`occlude`, `maxDistance`, `fade`), `follow(actor)`, `unfollow()`, `setVisible` and `release()`. While it **follows an
actor it moves and turns with it**: `at` and its rotation are from the actor's own place and facing. The actor's bones
are not offered yet (a hat follows Link's place, not his head).

What is drawn of the file:

- The default scene's triangles, each node's transform applied (its `matrix`, or translation, rotation and scale), in its
  **rest pose**: skins, animations and morph targets are not read yet. glTF's axes are the game's: +y up, metres, its
  front +z.
- Each material's **base colour**: its `baseColorFactor` and its `baseColorTexture`, a **PNG** (a JPEG is refused: save
  the textures as PNG), repeated and filtered linearly; `alphaMode` opaque, masked at its `alphaCutoff`, or blended.
- Each material's **maps** besides its base colour, read with the base colour's texture coordinates:
  `normalTexture` (and its `scale`: the faces' small bumps catch the light; tangents worked out from the texture
  coordinates, a two-channel map's z made again), `occlusionTexture` (red: how much of the light from everywhere
  reaches it), `emissiveTexture` and `emissiveFactor` (its own light, with `KHR_materials_emissive_strength` for more
  than 1: lava, embers, a lit window), and `metallicFactor`, `roughnessFactor` and `metallicRoughnessTexture` (green
  roughness, blue metallic). A material that says any of the last three **shines**: highlights of its light and lamps,
  and a reflection of a sky made of the light's colours (not of the scene: there is no reflection of the world
  around it); one that says none is matte, as before. Blender's exporter writes `metallicFactor` 0 for a material
  that is not metal. A `game:` map works as the base colour's does: the game's `_Nrm`, `_Rgh`, `_AO` and `_Emc`
  textures beside its `_Alb` (a game `_Rgh` as `metallicRoughnessTexture` is the game's roughness alone, no metal:
  `roughnessFactor` multiplies it, so 1 keeps the game's own, and less makes the surface glossier than the game's,
  wet-looking under a lamp at night; its metal is `metallicFactor`'s, none when it says none); a map the
  player's game does not have is left out, not refused (the base colour's texture still is), and a game map read as
  data is halved to 256 pixels a side (a colour to 512).
- Each vertex's **colour** (`COLOR_0`: RGB or RGBA, floats or normalised integers), multiplying its part's base colour:
  a light baked into the mesh (in Blender, a colour attribute baked with Cycles: Bake > Diffuse or Ambient Occlusion,
  Output > Active Color Attribute; the glTF exporter writes it with Data > Mesh > Vertex Colors on). A mesh without
  one is white. The model's light and lamps light it on top: bake what does not change (the shade in a room's
  corners), light what does.
- **The game's own textures, by name**: an image whose `uri` is `game:<name>` (`"images": [{ "uri":
  "game:CmnTex_Rock_Goron_Block_T_Alb" }]`) is the game's `Tex/<name>.bntx.zs` as the player's game has it (a texture
  pack's replacement included), read when the model is and halved to 512 pixels a side at most (the game's are 1024 and
  2048: a quarter of the bytes each, room for a whole village in a mod's 64 MB). The mod ships the name only, never the texture:
  a model can wear the game's stone, wood and roof tiles and still be the mod's own work, which keeps a mod free of
  the game's files. Names are letters, digits and `_` (the file's name in `Tex/` without `.bntx.zs`); a name the game
  has no texture of fails the read, saying so. `Longshot.exe mod check` checks the name's form only: the texture is
  the player's. In Blender, export the material with any image and set the image's URI to `game:<name>` after the
  export (the exporter writes files only), or name the image `game:<name>` and rewrite it in your export script.
- Lit by **one light and an ambient**, not by the game's lights and shadows: it looks like an overlay object, not a game
  actor. By default the light is white from above, a little to the side; `gfx.world.setLight` gives the mod's models
  its own (below). Both sides of each face are drawn.
- Its parts hide each other as solid things do (the renderer's own depth); opaque and masked parts first, blended ones
  after them; and the scene in front of it hides it as it hides the other shapes.
- A file that requires an extension (`extensionsRequired`: Draco, meshopt, KTX2 textures...) is refused; a primitive
  that is not triangles (points, lines, strips, fans) is left out, and the log says how many.

### The models' light

`gfx.world.setLight(light)` sets the light every model of the mod is lit by, from the next frame: a sun or a moon
(`elevation`, degrees over the horizon, and `azimuth`, which way it stands as an actor's yaw; its `color` and
`strength`) and the light from everywhere (`ambient` and `ambientStrength`), each face lit by
`ambient + sun x max(0, its normal . the way toward the sun)`, both times its base colour. Every field may be left out
(the default's: 61 degrees up, azimuth 40, white 0.55 over a white ambient 0.45); `null` gives the default back, as
the mod's stopping does. A map's models can so follow the hour (`game.state().timeOfDay`):

```ts
import gfx from "longshot/gfx";
import { state, update } from "longshot/game";

// (noon: a white sun high over a bright ambient; midnight: a dim blue moon over a dark blue one)
update.on(() => {
  const h = state().timeOfDay ?? 12;
  const day = Math.max(0, Math.sin(((h - 6) / 12) * Math.PI));   // 0 at night, 1 at noon
  gfx.world.setLight(day > 0
    ? { elevation: 10 + 70 * day, azimuth: ((h - 6) / 12) * 180 - 90, color: "#fff4e0", strength: 0.2 + 0.5 * day,
        ambient: "#d8e4ff", ambientStrength: 0.15 + 0.35 * day }
    : { elevation: 50, azimuth: 0, color: "#a8b8ff", strength: 0.12, ambient: "#4050a0", ambientStrength: 0.1 });
});
```

Setting the same light again costs nothing; a changed one lists the shapes again for the renderer (once a change, not
a frame: change it a few times a game minute, not each frame, for a slow hour).

`gfx.world.setLamps(lamps)` adds up to 8 **lamps**, point lights at places of the world: a torch, a forge's fire, a
lantern. Each is `{ at, color, strength, range }`: its light on a face turned to it is `color x strength` one metre
away, falling off with the square of the distance and faded smoothly to nothing at `range` metres. `null` (or `[]`)
takes them away, as the mod's stopping does. A torch that comes alight is a lamp added (set the list again).

```ts
gfx.world.setLamps([{ at: { x: 12, y: 101.8, z: 11 }, color: "#ff9c4a", strength: 1.5, range: 7 }]);
```

It is still not the game's light: no shadow, and the game's own actors are lit by neither the light nor the lamps.

## Style

`WorldStyle`, for lines, boxes and circles; each field may be left out:

| Field | What | Default |
|---|---|---|
| `color` | `"#rrggbb"` or `"#rrggbbaa"` | `#ffcc00` |
| `width` | Pixels at 1080 lines (scaled with the picture), the same near and far: 0.5 to 16 | 2 |
| `occlude` | Where the scene is in front of it: `"hide"` (cut by the wall's edge), `"fade"` (a third of its alpha: seen through walls), `"none"` | `"hide"` |
| `maxDistance` | Not drawn farther from the camera, along its view: 1 to 2,000 metres | 60 |
| `fade` | Faded out over this much before `maxDistance` | a fifth of it |

A billboard's `options` (`BillboardOptions`) have `color`, `occlude`, `maxDistance` and `fade` too, and:

| Field | What | Default |
|---|---|---|
| `image` | A PNG of the mod's folder (`icons/pin.png`; as an `Image`'s `src`: at most 2048 a side; 64 files and 16 MB decoded for the world layer's, apart from the UI's), tinted by `color`, as wide as its shape | none |
| `text` | A line of text in `color`, at most 128 bytes; letters past Latin-1 are drawn as `?` | none |
| `background` | A text's box behind its letters | none |
| `size` | Its height in the world, metres (0.02 to 50): smaller the farther it is | 0.5 |
| `pixels` | Its height on the screen instead, pixels at 1080 lines (4 to 540), at any distance | |

A billboard has an image or a text, not both (make two), and a size or pixels, not both. With neither image nor text it is
a square of its colour: a marker. An image is read and decoded off the game's thread (as the UI's images are): the
billboard is drawn once it is ready.

Shapes are drawn in their own colours, as overlay objects: **the game does not light them** and they cast no shadow.
To look like part of the game, a thing has to be a game actor.

## Where they are drawn

- In the 3D scene only, where the game draws it through its gameplay upscale: not over menus, movies or loading screens.
- After the upscaler (DLSS, FSR, XeSS, the game's own network or Off), at the output's size, so lines and letters stay
  sharp; under the mods' screen effects after the upscale (a colour grade applies to them too) and the game's HUD. Frame
  generation's made frames carry them.
- Tested against the scene's depth pixel by pixel. A line lying on the ground or a billboard standing on it is not hidden
  by the ground under it: a small bias, more far away.
- With `<World>` of `longshot/ui`, a mod's UI can stand in the world too: a whole layout (a name and a health bar) over
  an actor, faded as a whole behind walls ([ui.md, World](ui.md#world-labels-over-the-world)), or, with
  `occlude="depth"`, drawn by this layer in the same pass, after the shapes, as a billboard cut by a wall's edge
  ([ui.md, In the scene](ui.md#in-the-scene-occludedepth)). A billboard of the world layer is a single picture or line of
  text.

## Limits

| Limit | Value | Past it |
|---|---|---|
| Shapes a mod | 2,000 | `LimitError` |
| Primitives a mod | 16,384 (the table above; a model 1) | `LimitError` |
| Primitives of every mod together, a frame | 65,536 | the rest not drawn, the log says so |
| A model's file and the files it names | 64 MB | `ArgumentError` |
| A model | 200,000 triangles, 600,000 vertices, 64 textures of at most 2048 pixels a side, 1,024 parts, 4,096 nodes | `ArgumentError` |
| A mod's models, once read (meshes and textures) | 64 MB, while a handle or a shape holds them | `LimitError` |
| A mod's models being read at once | 4 | `LimitError` |
| Triangles a mod's model shapes draw together | 200,000 | `LimitError` |
| Models of every mod together, a frame | 16,384, and 4,000,000 triangles | the rest not drawn |

The renderer draws all the shapes in one pass of its own pipeline. Its cost is a few draws of a few thousand quads: well
under a millisecond of GPU time for what fits in the limits. Models are drawn before them in a pass of their own, one
draw a part; a model's mesh and textures are uploaded once, at the first frame it is drawn (32 MB at most a frame: a
large model may take a frame or two to appear).

## The permission

`gfx.world` is **low**: *Can draw its own shapes and labels in the game's world*. It is drawing only, as data the game
checks and the renderer's own shaders draw: no shader of the mod's runs, and nothing is read back.

## Testing in the fake game

The fake game checks what the game checks at each call. A test reads `game.gfx.world.shapes` (each shape as the mod set
it: `kind`, `a`, `b`, `radius`, `color` as `0xRRGGBBAA`, `width`, `occlude`, `maxDistance`, `fade`, `image`, `text`,
`background`, `size`, `pixels`, `visible`, `follow`, and a model's `model`, `rotation`, `scale`) and
`game.gfx.world.items()`, the primitives the renderer would draw this frame (a box as its 12 lines, a shape that follows
an actor at the actor's place, a model as one item of kind `model` with its `light`: `toward`, the way toward its
sun, and its `color` and `ambient`, each colour times its strength, linear, as `setLight` made them; and its `lamps`,
each its `at`, `range` and `color` times its strength). `game.gfx.world.models` lists the models read. The
fake game checks a model's path and that the file is glTF 2.0; what the game's reader refuses inside a file, and the
triangles' and bytes' caps, it leaves to the game. A `game:` texture is one grey texel there (the fake game has none of
the game's files): a model that names one reads, and its name is checked.

## For contributors

The game side's half is `api::services::gfx` (`game/crates/api/src/services/gfx.rs`: the shapes, their checks and
caps), its frame's list handed to the renderer by `longshot-game::world` (`game_world_draws`), which the renderer copies
into its own primitives at once (`gpu/vk/world_list.h`: a box's 12 edges, a circle's 48 segments, a billboard's image by
its id; the primitives' layout `gpu/vk/mod_world.h`), and draws in `gpu/vk/vk_world_layer.cpp` with its math in
`gpu/vk/world_layer.h` and its shaders `gpu/vk/shaders/world.vert` and `world.frag`. The same pass draws the
World roots of `occlude="depth"` from the atlas the overlays draw them into (`world_labels_*` in
`gpu/vk/vk_world_layer.h`; `gpu/vk/vk_ui.cpp`, `gpu/vk/vk_paint.h` `offscreen`). The rules are
[architecture: the world layer](../dev/reference/architecture.md#the-world-layer). Checked by
`api::services::gfx`'s tests and `tests/test_gfx_world.py`.
`RX_VK_WORLD=0` draws no mod's shapes, for an A/B.

Models: the file is read by `content::assets::gltf` (`game/crates/content/src/assets/gltf.rs`: the GLB or JSON, its
buffers, accessors, nodes and materials, every offset and count checked) on the models' reader thread of
`api::services::models`, which holds each as a `WorldMesh` and charges its bytes to its mod; `api::services::gfx` draws
it as a shape. `longshot-game::world` publishes the models as their own list (`game_world_models`, `GameWorldModel` and
`GameModelMesh` in `game/game.h`), the renderer copies and checks each mesh once by its id (`gpu/vk/world_models.h`)
and draws them in `gpu/vk/vk_world_layer.cpp` (`draw_models`, shaders `model.vert` and `model.frag`). Checked by
`content`'s, `api::services::models`' and `longshot-game::world`'s tests and `tests/test_gfx_world.py`
(`tests/world_models_test.cpp`).

### What a game run must confirm

None of this has been seen in a game run yet. One run with [debug-hitboxes](examples/debug-hitboxes) in Kokiri Forest,
on the game's own upscale and on DLSS or FSR:

1. **The camera**: the ring lies on the ground around Link and stays there as the camera turns (the scene's view-projection
   from the game's camera block, its jitter taken out: a ring that swims or sits a little off says the matrix or the
   jitter's sign is not the one assumed).
2. **Up**: the marker stands above Link, not below him (the picture's rows from the top, as the game's own draws are).
3. **The depth**: a box behind a wall is dimmed (`fade`) where the wall covers it and whole elsewhere; the ring is not
   hidden by the ground it lies on (the bias), and the depth's model (`world_depth.h`) is the scene's.
4. **The HUD**: hearts and buttons over the shapes; with FSR 3.1 frame interpolation, the shapes in the made frames.
5. **The cost**: the frame time with 32 boxes against none, inside the 2% band; with no shape, nothing (gate 5).

And with a model (a textured `.glb` exported from Blender, one with a blended part):

6. **Its place and facing**: it stands where `at` says, its front along +z at yaw 0, upright; attached to Link, it moves and
   turns with him.
7. **Its faces and light**: lit from above on its top (not from below: the front faces are the ones assumed), its parts
   hiding each other, its blended part over what is behind it; its texture the right way up.
8. **The depth**: hidden behind a wall as the boxes are, not cut by the ground it stands on.
9. **The cost**: the frame time with a 50,000-triangle model drawn 4 times against none, inside the 2% band.

A `<World occlude="depth">` is drawn by this layer too: what a run must confirm of it is in
[ui.md](ui.md#what-a-game-run-must-confirm).
