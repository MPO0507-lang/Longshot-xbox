# The catalog: the game's models in Blender

This page is the catalog submod's (`local/campaign-catalog`, `game/campaign-tools/catalog`): how to set it up and use it,
and what the catalog folder holds. Its tools are in `game/campaign-tools/catalog/tools/`, its guard in `game/campaign-tools/catalog/test/`.

A map's empties name game actors (`actor = "<Actor>"`) and its materials name game textures (`game_texture`), which
Blender cannot show by itself. The catalog shows them: the game's own models and pictures, and whole game maps to lay a
map out against, **from your own game**, never saved in a map's file, never exported, never shipped.

## Set it up

1. **Write the catalog** with Longshot's builder, from the campaign's folder (Longshot's `docs/modding/tools.md`,
   "catalog"):

       Longshot.exe mod catalog . --maps KakarikoVillage_Child,GoronCity_Child,DeathMountainTrail_Child
                                                       # (--game <a built game> from a dev builder)

   It reads every actor and texture name the campaign's files name (and `--actors`, and each `--maps` map's actors)
   from your game, and writes them to `~/.local/share/longshot-dev/catalog/<mod id>` (or the builder's cache's
   `catalog/<mod id>`, its default `--out`): outside the repository. Run it again after the campaign names new ones: an
   entry already written is kept.
2. **Build its Blender libraries**:

       blender -b --factory-startup --python game/campaign-tools/catalog/tools/catalog_build.py [-- <catalog folder>]

   `game/Actors.blend`, `game/Materials.blend`, `game/Maps.blend` (the game's, from step 1) and
   `campaign/Props.blend`, `Items.blend`, `Enemies.blend`, `NPCs.blend` (the campaign's own, from this repository's
   `data/`), with their asset catalogs (below). Again after step 1, and after a prop, an item or an enemy changes.
3. **Install the add-on** once: Edit > Preferences > Add-ons > Install from Disk > `game/campaign-tools/catalog/tools/catalog_setup.py`
   (or run it in Blender's Text Editor). It adds two asset libraries, "Longshot game" (`game/`: linked, never
   appended: a map's file names an asset, it never holds its bytes) and "Longshot campaign" (`campaign/`: appended),
   and a sidebar panel, N > Longshot. An installed
   copy finds these tools in the open map's campaign (`game/campaign-tools/catalog/tools` above the map's folder).

Where the catalog is found: the env `LONGSHOT_CATALOG` (the folder itself), else
`~/.local/share/longshot-dev/catalog/<mod id>` (a Longshot developer's shared folder; the outermost `mod.toml`'s id
above the open file, its `/` a `.`), else the builder's cache's `catalog/<mod id>` (`$LONGSHOT_CACHE/catalog`, else
Linux's `~/.cache/longshot/launcher/work/longshot-builder/catalog`). **On Windows or macOS, or with the catalog
written elsewhere (`--out`), set `LONGSHOT_CATALOG`** before starting Blender. `<mod id>` is your campaign's
(`magicbean.flame-of-hope` for Flame of Hope).

## Use it

- **Show the game's models** (the panel's button, or `catalog.show()` in Blender's Python console): each `actor` empty
  shows its actor's model under it, standing as the game places it; each `game_texture` material wears its picture.
  **Hide them** takes it all away. What is shown is in a hidden collection `__catalog__` and marked `catalog`.
- **A save** takes it away first and shows it again after (the add-on's save handlers, `catalog.register()`): a saved
  map holds none of it.
- **An export** (`game/mods/campaign-maps/tools/export_map.export`) takes it away first too (`catalog.away`), and takes out of the
  scene for its time anything linked from the catalog's files (an overlay, an actor's collection dragged in).
- **The asset browser** (link its assets, never append them: [Appended by mistake](#appended-by-mistake)): "Longshot game" lists Actors (by kind), Materials (`game:<Tex>`, carrying `game_texture`:
  drag one onto a mesh of the map's look) and Maps. "Longshot campaign" lists the campaign's own: **Props** (each an
  empty `prop = "<id>"`: dragged into a map it places one, as the maps submod's
  [props](../../../mods/campaign-maps/docs/props.md) say; its shown copy is let go at the next Show, so the map's file keeps none),
  **Items** and **Enemies** (each glb of `data/items/<id>/`, `data/enemies/<id>/`, a collection under
  `Campaign/Items/<id>`, `Campaign/Enemies/<id>`: to look at, or lay a map's goods out with; marked `game_body`, so the
  maps' exporter never exports one dragged in) and
  **NPCs** (each NPC of `data/npcs/<id>/` its look, the game's actor's collection linked from `game/Actors.blend`).
- **A whole game map as an overlay**: `game/Maps.blend` has each `--maps` map as a collection (Game/Maps) of its
  placements, each an instance of its actor's collection from Actors.blend, in the game's place, turn and size (an
  actor with no model: a small named empty). Link it into a map's file (File > Link, or drag it from the asset
  browser) to lay the map out against. It is no mesh of the map's and never exported.
- **Other submods' previews**: a submod with a `tools/catalog_preview.py` (`show(scene, col)`: draws under the hidden
  collection `col`, everything it makes marked `catalog`) is shown and hidden with the catalog; the catalog submod
  knows none of them by name.

## Edit a game map

One of the game's own maps changed where the game has it, its changes alone kept in the campaign
(`data/mapedits/<id>/mapedit.json`: the maps submod's [mapedit.md](../../../mods/campaign-maps/docs/mapedit.md)), with
`tools/game_map.py`. The map must be in the catalog (`mod catalog --maps <Map>`, or `--all-maps`), written by a
`mod catalog` that gives each placement its `hash`.

    import sys; sys.path.insert(0, "<Longshot>/game/campaign-tools/catalog/tools"); import game_map
    game_map.edit("KakarikoVillage_Child", "kakariko-market")

opens a working file of the map (`<catalog>/edits/<id>.blend`: the catalog's, never the repository's; **it takes the
place of the file open in Blender without asking: save your work first**): each placement
an empty in the game's place, turn and size (`actor`, `game_hash`, `game_layer`), its actor's model shown, the edit's
changes already applied. Move, turn, size or delete empties; change an empty's `actor`; add one (an empty with
`actor = "<Actor>"`, or a game actor's collection dragged in from "Longshot game", then `game_map.place(ob)`; its
`game_layer` `dynamic` unless set `static`). Then

    game_map.export()

writes the changes alone: a deleted placement's `remove`, a moved one's `set`s, a new one's `add` (its hash made of
the campaign's id, the edit's and the object's name: rename one and it is another placement). The same scene writes
the same file, byte for byte; `edit` again makes the working file anew from the catalog and the file, so it can be
thrown away. `test/test_game_map.py` checks it (Blender, headless: no change when opened, a move, a removal and an
addition exported alone, twice the same, the same after opening again).

## Appended by mistake

The game's library is **linked**, never appended: a map's file then names an asset, and Blender reads its model from
the catalog each time. The add-on sets "Longshot game"'s Import Method to Link. An asset appended all the same (the
asset browser's Import Method changed, File > Append, or Make Local on a linked one) would put the game's own mesh,
material and picture data in the map's file. So:

- `catalog_build` marks every data-block of the game's libraries, `longshot_catalog = 1` and
  `longshot_catalog_source` (its file and asset: `game/Actors.blend: Obj_Pot_A_01`). The mark stays on an appended
  or made-local copy.
- **The sidebar** (N > Longshot) lists every such data-block of the file in red, with **Remove appended game assets**
  (one click; undo takes it back). Then add them again from "Longshot game", linked.
- **A save** cannot be refused by an add-on (Blender lets no handler stop it), so it holds them out: each appended
  game mesh is written empty (its geometry kept aside and given back after the save, the session unchanged), and an
  error names each one and the fix (printed, and a popup in the window). Remove them and save again.
- **Never pack: a save holds a packed game picture out too.** An appended picture is a path into the catalog, unless
  it is packed into the file (File > External Data > Pack Resources, or Automatically Pack Resources): a packed one
  would be the game's texture saved in the map's file. So a save **unpacks** every appended game picture that is
  packed (for good: its packed bytes are dropped, nothing is written to disk, and the image names the catalog's file
  again), and with Automatically Pack Resources on it keeps the game's pictures out of that pack (in the saved file
  such an image has a name and no path; in the session its path is back after the save). The save's error names
  them, and the panel lists a packed one as "packed: a save unpacks it" and, after, what the last save kept out. The
  map's own pictures are packed as you asked. Still keep packing off in a map's file, and remove appended assets
  (the panel's button): the export refuses the file until they are gone.
- **An export refuses** a file holding any: `export_map.export` raises before anything is written, naming them. The
  maps submod reads the mark itself, so it refuses them with no catalog submod beside it too.
- The guard checks it (an appended `Obj_` asset: found, the export refused with nothing written, the save holding none
  of its geometry, removed, the export the same again; a picture appended and packed: the saved file holding none of
  its bytes, the same with Automatically Pack Resources on, the export still refused).

## The guard

After changing the exporter, the catalog or a preview, run it on a map (`catalog_build` first, for the marks):

    blender -b --factory-startup data/maps/<map>/map.blend --python game/campaign-tools/catalog/test/test_catalog.py

It checks the map exports byte for byte the same shown, hidden, with a game map and an actor linked in, and with no
catalog submod at all (the maps submod alone); that a save holds none of it; that an appended game asset is refused
by the export and held out of a save, a packed game picture with it (the picture it packs is noise it makes itself,
never one of your catalog's); and that hiding leaves nothing behind. Add `--python-exit-code 1` before `--python` for
a failing exit code when the script itself stops on an error.

## The catalog folder

    <catalog>/
      index.json                 what `mod catalog` wrote (below), carrying the game-data notice
      game/models/<Actor>.glb    each actor's model (its shapes' first LOD, a material each, its albedo by path)
      game/textures/<Tex>.png    each texture's level 0, as the game's renderer decodes it
      game/maps/<Map>.json       each --maps map's placements
      game/Actors.blend          catalog_build: each actor a collection asset (Game/Actors/<kind>)
      game/Materials.blend       catalog_build: each texture a material asset `game:<Tex>` (Game/Materials)
      game/Maps.blend            catalog_build: each map a collection asset of instances (Game/Maps)
      game/blender_assets.cats.txt      catalog_build: the game library's asset catalogs, below
      campaign/Props.blend       catalog_build: each prop of data/props an object asset (Campaign/Props)
      campaign/Items.blend       catalog_build: each glb of data/items/<id>/ a collection asset (Campaign/Items/<id>)
      campaign/Enemies.blend     catalog_build: each glb of data/enemies/<id>/ (Campaign/Enemies/<id>)
      campaign/NPCs.blend        catalog_build: each NPC's look, linked from game/Actors.blend (Campaign/NPCs)
      campaign/blender_assets.cats.txt  catalog_build: the campaign library's asset catalogs
      .run/                      (optional) a dev builder run from here: never in a repository either

`index.json`: `catalog` (its format, 1), `notice`, `mod` (the mod it was written for), `game` (which game it was read
from), `actors` (name to `{"file": "game/models/<Actor>.glb", "model", "textures": [...]}`; `file` is what these
tools read, and an actor with no model has none), `textures` (name to its
png), `maps` (name to `{"file", "placements"}`), `missing` (what could not be decoded: cube maps, arrays).

A map's JSON: `{"map", "notice", "placements": [{"actor", "hash" ("0x" and 16 hex digits, its `Hash`), "layer":
"static" | "dynamic", "position": [x, y, z],
"rotate": [x, y, z] (radians), "scale": [x, y, z]}]}`, in the game's space (Y up).

The asset catalogs (fixed ids: a rebuild keeps every asset in its place in Blender): **Game/Actors/** `Land`, `Obj`,
`Npc`, `Enemy`, `Item`, `Other` (by the actor's name's first word), **Game/Materials**, **Game/Maps**; and the
campaign's: **Campaign/Props**, **Campaign/Items/<id>**, **Campaign/Enemies/<id>**, **Campaign/NPCs**.
The campaign's are made of the repository's own files (only NPCs.blend links the game's models), yet they live in
the catalog folder too: built beside the game's, never committed.

## Never in a repository

The catalog is your game's: never commit or ship it, nor copy anything of it into `data/`, nor a `.blend` that links
it. Its `index.json` carries the notice; `mod check` and `mod pack` refuse a folder holding it, and `.gitignore` names
`catalog/`.

## Not yet

The textures that are no plain picture (cube maps, arrays: a tree's billboard shows white); a game ground's blended
layers (its pieces show one texture or white).
