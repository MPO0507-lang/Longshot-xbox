# Mapmaking toolbox: Maps

`system/campaign-maps`, one of Longshot's Mapmaking toolbox system mods: the campaign's maps (`data/maps/<id>/map.json` and
its scene `map.glb`, as Blender exports it, format `flame.map/1`: game/mods/campaign-maps/docs/map.md). It is anchored at the campaign's
`data/` (`anchor = "data"`), so another campaign can carry it over its own `data/maps`.

| | |
|---|---|
| content (`src/content.ts`) | the campaign's edits of the game's maps (`data/mapedits`) given as placement patches; each map, or group of maps joined by seams, made a map of the game: its arrivals, the game's actors placed (the pickups laid as their items), its solids and water; the flags its placements are there by; the start's map is the one a New Game loads (`game/campaign-lib/src/maps/begin.ts`, shared: the NPCs lay the maps out from the same first map) |
| runtime (`src/runtime.ts`) | a map's look (`look.glb`) drawn and its music and ambient played while Link is in it; its exits and seams taken |
| `src/struck.ts`, `src/heave.ts` | a placement struck or gone sets its flag; a rock too big for the game lifted through the game's small one |
| `src/eyes.ts` | an eye switch hit by a shot (`eye`, `by`) sets its flag; a placement shown or hidden under the Lens of Truth (`lens`) is its presence on the game's own flag, read with the scene (`game/campaign-lib/src/maps/map.ts`) |
| `src/gimmicks.ts`, `src/chests.ts` | the game's switches and torches telling the campaign they are on (`on`, `lit`), a slingshot shot's target (`shot`), a placement that falls (`falls`): `data/maps/gimmicks.json`; a chest kept opened |
| `src/presence.ts` | an edit's `presence`: a game map's placement there only under a flag, taken away as its map loads (the loading screen held; `read.placements`, `actors.despawn`) while its flag says not there, or in play once it does (docs/mapedit.md, "A placement there by a flag") |
| `src/rooms.ts`, `src/pieces.ts` | a map's rooms (drawn while Link is near, moved and shown from code or by a flag) and its pieces by a flag |
| `src/clock.ts` | the day at the player's speed (the setting *Time speed*) |
| debug page | "Maps": each map's teleports and objects, each with Go, and its rooms (shown, hidden, played, at rest); its texts in `strings/` (English, French) |
| export `goTo(map, arrival?)` | Link taken to a map's arrival (true once there); its caller needs `state.write` (a guarded export) |
| exports `room(map, name, ask)`, `rooms()` | a room shown, posed or played from another mod (its caller needs `gfx.world`); every room as it is now (open to any mod: a read) ([docs/map.md](docs/map.md), Rooms) |
| export `music(file \| null)` | a music in the map's music's place (a minigame's round), `null` the map's own back; its caller needs `audio` |
| export `laid()` | the maps as laid out (each map's place, ground, walks and ways), for the mods placing things in them (open to any mod: a read) |

**Guarded exports.** An export runs with this mod's permissions, not its caller's (Longshot's mods-together.md, "Who
is calling, and guarded exports"): the three that act ask their caller for the permission they use (`guard`), and a
mod without it gets PermissionError; the two reads (`rooms`, `laid`) use no permission and answer any mod.

**Names.** The maps are this submod's content, so their game names are its own: `M<word>_<GameId>`, the word the
FNV-1a of `system/campaign-maps` (`mapGameName` in `game/campaign-lib/src/maps/names.ts`; a joined group is named by its first
map). The flags its placements are there by are its own too (`system/campaign-maps:<Flag>` from another mod).

**Shared code** (`game/campaign-lib/src/maps/`, in the campaign's package, vendored): a map and its scene read (`map.ts`, `glb.ts`, `read.ts`), where
each map lies in the game (`places.ts`: `setPlaces(placesOf(maps, first))` once read, then `placed`, `originOf`), its
game name and which map Link is in (`names.ts`). The campaign's NPCs, battles, scenes and minigames import them as
`@longshot/campaign-lib/maps/<file>` and run them as their own; a mod that does names this submod as an optional
dependency (`"? system/campaign-maps >= 0.1.0"`) and asks for the laid maps through `useMapsLaid` (it answers
null with no maps mod in the game).

**Its code** is `src/`, with its comments: edit it there. `vendor/` holds the shared code it imports
(`@longshot/campaign-lib`), written by `python3 -I game/campaign-lib/vendor.py` at Longshot's root, which also makes
the `game/mods/node_modules` link an editor resolves it through: never edit `vendor/` by hand.

## Works alone / with

Every sibling is optional (`"? <id> >= 0.1.0"` in `mod.toml`): the mod makes and runs its maps without any of them,
and only what reaches a missing one is off, said once in its log (`<sibling> is not here: <feature> is off`). A scene
that ASKS for a missing sibling is refused by name as the game starts, never laid with the thing dropped.

| Sibling | What it adds | Without it | Refused without it |
|---|---|---|---|
| none (truly alone) | The maps made and run: looks, music, exits and seams, the game's actors placed, rooms, the clock, the debug page | - | - |
| **flags** | The campaign's flags kept with the playthrough: a chest opened, a switch pressed, a torch lit, an eye hit, a thing struck or gone, an exit's `open`, a placement's `presence` | Every campaign flag reads unset and none is set: nothing stays done (a chest gives again, a placement by a flag is as with the flag unset, an exit that opens on a flag stays shut). Said once: `maps: no flags mod keeps the maps' flags: ...` | - |
| **pickups** | The campaign's pickups laid where a scene's empty says (`pickup = "<id>"`) | No pickup is read or laid | A scene with an empty `pickup`: `<scene>: lays the pickup <id>: asks for a pickup laid in a map ...: the pickups mod (<id>) is not in this game` |
| **shops** | The shelf shops laid where a scene's empties say (`shelf = "<shop>"`, `"<shop>/<n>"`) | No shelf is laid | A scene with an empty `shelf` |
| **items** | The campaign's own items (its tiers) as things a map places: a chest's drop, an item lying there, by the tier's game name | The game's own items only (`Item_Bottle` in a chest needs no mod) | A scene that places a tier's game name (`Item_<the items mod's word>_<Tier>`) as an actor or in a placement's `params` |

The start's file (`data/start`) is read for the map a new game loads; the start mod itself is not reached.

`Longshot.exe mod test game/mods/campaign-maps` runs its tests with the campaign beside it (`test/campaign.ts`); alone (the mod's
folder out of the campaign), those are skipped and its own run: with no campaign (`test/alone.test.ts`), with small
campaigns of its own (`test/fixture*`: one asset of each structure it reads; maps and nothing else; a mistake said in
words).

**The setting** (the Mods tab): *Time speed* (the day at 0.5x to 4x the game's pace). A map's look is the game's
own models by default; a map opts out in its data (`"gameLook": false` in its `map.json`: Longshot's world layer
draws its `look.glb`): [docs/map.md](docs/map.md), "The look as the game's models".

## For mapmakers

Everything a map needs is in this submod, so another campaign takes it whole. Nothing in its code names a map, a flag
or an actor of Flame of Hope: the docs' Emberfall, Ember Mine and their flags are that campaign's, as examples. A
campaign brings `data/maps/<id>/` and, only if it uses them, `data/maps/gimmicks.json`, `data/props/`,
`data/mapedits/`, the pickups' and the shops' data and the start's ([docs/map.md](docs/map.md), "For another
campaign").

| | |
|---|---|
| [docs/map.md](docs/map.md) | the map's API: what each object of the Blender scene is by its custom properties (actors, arrivals, exits, seams, walls, water, pieces by a flag, gimmicks, eyes), `map.json`, the light and lamps, the materials' game textures and maps |
| [docs/mapedit.md](docs/mapedit.md) | an edit of one of the game's own maps (`data/mapedits/<id>/`): placements removed, moved or added by Hash, their parameters (`Dynamic`: a chest's drop) set, made in Blender with the catalog submod's tool; placements there only under a flag (`presence`) |
| [docs/props.md](docs/props.md) | the campaign's own props (`data/props/<id>/`: a decoration or an object made in Blender), placed by an empty `prop = "<id>"` |
| [schemas/map.schema.json](schemas/map.schema.json), [schemas/gimmicks.schema.json](schemas/gimmicks.schema.json), [schemas/prop.schema.json](schemas/prop.schema.json) | the JSON Schemas of `map.json`, `gimmicks.json` and `prop.json` (for an editor) |
| `tools/export_map.py` | the exporter: Blender's scene to `map.glb` (the map), `look.glb` (what is drawn), a `piece-<flag>.glb` a presence, the Sun and lamps; from Blender's Python console: `import sys; sys.path.insert(0, "<Longshot>/game/mods/campaign-maps/tools"); from export_map import export; export("<campaign>/data/maps/<id>")` |
| `tools/map_kit.py` | a make script's helpers: boxes and empties with their custom properties, `room` (a collection by a flag), `sun` (keys through the day) and `lamp`, `finish` (save the .blend, export) |
| `tools/build_kit.py` | meshes in the game's own textures by name (`game_material`, `cuboid`, `cylinder`, `roof`, `arch`...): no game file in the campaign |
| `tools/props.py` | a map's props placed at its export (export_map) and drawn under their empties in Blender ([docs/props.md](docs/props.md)); `tools/test_props.py` its check; `tools/catalog_preview.py` the preview the catalog submod shows, when it is there |
| `tools/bodies.py` | the game's actors' collision drawn in Blender, to check a map before a run (read from the player's game, never exported) |

A map is a folder `data/maps/<id>/`: its `map.json`, its `map.blend` and the files the exporter writes. Start one
from a make script (`blender -b --factory-startup --python data/maps/<id>/make.py`: Flame of Hope's
`data/maps/*/make.py` are worked examples; a make script puts `game/mods/campaign-maps/tools` on `sys.path` and imports `map_kit`
and `build_kit`), then edit `map.blend` in Blender and export again. A campaign's lights (its days, its caves) are its
own: pass `sun` your own keys (Flame of Hope's are in its `tools/lights.py`, not this submod's).
