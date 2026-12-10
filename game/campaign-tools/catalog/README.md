# Mapmaking toolbox: Catalog

`game/campaign-tools/catalog`, tools of the campaign, of **tools alone**: no script, nothing in the game.
It shows the game's own models, textures and whole maps in Blender while a map is made, from **your own game**:
Longshot's `mod catalog` writes them to a folder on your PC, outside every repository, and these tools read it. Nothing
of it is ever saved in a map's file, exported or shipped.

| | |
|---|---|
| [docs/catalog.md](docs/catalog.md) | how to set it up and use it: write the catalog, build its Blender libraries, the add-on, show and hide, a game map as an overlay; the catalog folder's layout |
| `tools/catalog.py` | show and hide: each `actor` empty's model, each `game_texture` material's picture, other submods' previews (`tools/catalog_preview.py` of theirs); `away`, the save handlers |
| `tools/catalog_setup.py` | the Blender add-on: the asset library, the sidebar panel (N > Longshot) |
| `tools/catalog_build.py` | the catalog's Blender libraries, built from the folder `mod catalog` wrote |
| `tools/game_map.py` | a game map edited in Blender, its changes alone exported to `data/mapedits/<id>/` (the maps submod applies them); `test/test_game_map.py` its check |
| `test/test_catalog.py` | the guard: a map exports byte for byte the same with the catalog shown, hidden, or with no catalog submod at all |

**What it reads and writes.** It reads the catalog folder alone (what `mod catalog` wrote from your game: never the
game's own folder) and the campaign's `data/` (its props, items, enemies and NPCs, for the campaign's own library).
It writes into the catalog folder (`game/*.blend`, `campaign/*.blend`, `edits/<id>.blend`, the asset catalogs) and, in
the campaign, one kind of file only: `data/mapedits/<id>/mapedit.json`, a game map's changes by hash and name. No
model, picture or map of the game's is ever written into the campaign: a game asset appended into a map's file by
mistake is held out of every save (its meshes written empty, its pictures unpacked when they were packed) and refused
by the export.

**In a campaign of your own.** Nothing here names Mapmaking toolbox: the tools find the campaign above the open file (or
the working folder) by its `mod.toml` and `data/`, and its catalog by that `mod.toml`'s id. Take the folder whole.
Where the catalog is looked for (and `LONGSHOT_CATALOG` for Windows, macOS or another place): [docs/catalog.md](docs/catalog.md).

**Layering.** The maps submod never needs this one: `game/mods/campaign-maps/tools/export_map.py` loads `catalog.py` on the side
when it is beside it (`game/campaign-tools/catalog/tools`), and an export takes whatever it shows away first. A campaign without this
submod makes and exports its maps the same, byte for byte (the guard checks it). Another campaign takes the folder whole.

**Longshot's side** stays in Longshot: `Longshot.exe mod catalog` (the builder's `mod` command: Longshot's
`docs/modding/tools.md`, "catalog", on its `feat/campaigns` branch until it is merged) reads the player's game and
writes the folder.

`Longshot.exe mod test game/campaign-tools/catalog` has nothing to run (no script); its check is the Blender guard:
`blender -b --factory-startup data/maps/<map>/map.blend --python game/campaign-tools/catalog/test/test_catalog.py`.
