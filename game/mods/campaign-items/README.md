# Mapmaking toolbox: Items

`system/campaign-items`, one of Longshot's Mapmaking toolbox system mods: the campaign's items (`data/items/<id>/item.json`,
format `flame.item/1`), each tier made an item of the game at the start, and everything they do in play.

It is anchored at the campaign's `data/` (`anchor = "data"`): its content module and its entry read
`items/<id>/item.json`, and the game builds the icons and meshes the tiers name from that folder too. So another
campaign can carry the same submod over its own `data/items`.

**For another campaign.** The code names no item: every item, tier, mesh, effect, shot and figure is the campaign's
data (`data/items/`), and a campaign with no `data/items` has none (the mod starts and does nothing; installed with no
campaign at all, it says so once in its log). The Ember Blade, the Frost Slingshot, the Tux Mask, the Sun Pearl, the
Goron Ember and the Star Iron (`rare-metal`) named in these pages are Flame of Hope's items, there as examples. What
is still the code's own, the same for every campaign: the sword button the halo and the trail follow (`y`,
`src/halo.ts` `SWORD`), the look's timings and sizes (`src/flames.ts`, `src/halo.ts`, `src/show.ts`), and Link's
actor being told by its file's start (`Player_`). The names in this page that hold `magicbean/flame-of-hope` are this
copy's ids: a copy of the mod under another id says its own (`game/campaign-lib/src/data/mods.ts`).

| | |
|---|---|
| content (`src/content.ts`) | every tier an item of the game (`Weapon_<word>_EmberBlade1`, `<word>` the word of this mod's id), in the slot its item names; its icon and its shadow; a tier drawn by a mesh has the game's model shrunk to nothing |
| look (`src/look.ts`) | a tier's mesh drawn over the game's actor it stands for: in hand, sheathed (each place its mount: `sheathed`, the place told by the grip's distance to Link's hand bone, `src/mount.ts` `placeOf`), held up in an item-get, lying on the ground; the 64 actors nearest Link are looked at each frame |
| halo, flames, shots (`src/halo.ts`, `src/flames.ts`, `src/shots.ts`) | the spin halo, a blade's aura and trail (on the blade by the mount its look is drawn by), a slingshot's shots; the halo and the trail follow the sword button in play only |
| the campaign's show (`src/show.ts`) | an item with a place of its own used the campaign's way (`slot: "own"`, `use: "own"`): held up in a glow, and the event `shown` (`{ item, tier, at }`, heard as `<this mod's id>:shown`) tells who listens |
| figures (`src/amiibo.ts`) | an amiibo held to the reader gives the item whose `amiibo` lists its character, once a playthrough (Flame of Hope's Tux Mask: a penguin's) |
| upgrades (`src/runtime.ts`) | the next tier in place of the one Link has, its cost paid (the debug page's Upgrade; a campaign's story gives and takes tiers itself, with the shared `items/purse`) |
| debug page | "Mapmaking toolbox: Items": each item's tiers, Give and Take, its upgrade (cost, flag), the halo played |

Its exports, for other mods (`load("system/campaign-items")`, each an async call):

| | |
|---|---|
| `lieAs(map)` | which of the game's items lying in the maps stand for a tier, `{ "<the lying actor's file>": "<tier id>" }`: the tier's mesh is drawn over each. Told by the mod that lays them, the pickups mod (`game/mods/campaign-pickups/src/main.ts`: the copies of the tiers drawn by a mesh); each call replaces the map before it, so one mod tells it |
| `stageLook(item, { hidden?, effects?, over? })` | a scene's staging of an item's look (the scenes submod): hidden on Link while a scene has it elsewhere, its effects scaled (0.2 to 5), reached over `over` seconds. The caller gives it back (`{ hidden: false, effects: 1 }`): the items keep it as asked until then |
| `fitMount(id, "drawn" \| "sheathed", mount \| null)` | fits an item's mount by eye while the game runs (a dev eval), until the game restarts; the values found go into the item's file |

Everything an item needs is in this submod, so another campaign takes it whole:

| | |
|---|---|
| [docs/tutorial.md](docs/tutorial.md) | start here: your first item, two tiers modelled in Blender, from nothing to Link holding it in the game |
| [docs/item.md](docs/item.md) | the item's API: `item.json`'s fields, its tiers, its look (a mesh drawn over the game's actor, or the game's own `model`), its icons |
| [schemas/item.schema.json](schemas/item.schema.json) | the JSON Schema of `item.json` (for an editor) |
| `tools/game_model.py` | a tier's look made for the game's own model (`model` in item.json: the game draws it lying, in hand, held up and in the menu): from the scene an item's make.py has just built, `<name>-game.glb` and its atlas and maps, in Zelda's Letter's plain material, its middle on the letter's bone. At the end of the make.py: `sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "mods", "items", "tools")); import game_model; game_model.export(coll, HERE, "<name>")` |

An item is a folder `data/items/<id>/`: its `item.json` and what it names (glb, icons). Its look is made by its own
make script beside it (`blender -b --factory-startup --python data/items/<id>/make.py`; `make_icons.py` for the
icons): the item's source, like its .blend. See Flame of Hope's own items (`ember`, `rare-metal` use `game_model.py`).

Another mod names an item by `"system/campaign-items:<Id>"` (`items.grant`, `items.held`: `own(tier)`); the
campaign's systems compute the game name with `tierGameName` (`game/campaign-lib/src/items/catalog.ts`), and tell
a tier's actor with `isTierOf(item, file, tier)` (the very item this mod made of it: not another mod's actor named
alike; `isTier(file, tier)`, without the item, goes by the end of the name alone).

What the start refuses, in words, with the file and the field (`game/campaign-lib/src/items/item.ts`,
`catalog.ts`): a field the structure does not have, a file an item names that the campaign does not have (meshes,
icons, models and textures, effects' pictures, the show's sound, a shot's mesh and ice rig), two tiers of one id or of
one name in the game (`x-1` and `x1`), a figure two items list, an upgrade's cost that names no tier and no game item,
a file that is not JSON.

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

The mod reaches one other mod, the flags, and names it optional (`"? system/campaign-flags >= 0.1.0"`): it
starts and plays its items with no other mod in the game.

| Sibling | What it adds | Without it |
|---|---|---|
| flags (`system/campaign-flags`) | an upgrade's `requires` of a campaign flag (`:SmithDone`) can be met: the flag is kept with the playthrough | the item file reads as it is (nothing is refused). A campaign flag reads unset and nothing can set it, so that upgrade cannot be had; the debug page says `needs :SmithDone (no flags mod is in this game to keep a campaign flag)`. A `requires` of one of the game's own flags, a cost in rupees or items, and everything else (tiers made, looks, effects, shots, figures, Give and Take) are as ever. Said once in the log: `flags is not here: keeping the campaign's flags (each reads unset, none is set) is off` |

Who reaches this mod (each names it optional, and says in its own README what it does without it): the pickups
(`lieAs`: a pickup lying in a tier's look), the scenes (`stageLook`), and every system that names a tier in its data
(a shop's offer, a pickup's `gives`, a prize, a step's gift): the game's own items (`Item_DekuNut`) need no items
mod there, only a campaign tier does.

Permissions (why each: the campaign's `REVISIT.md`): `content.add` (the tiers made items), `items.grant` and
`items.read` (give, take, what Link holds, the figures), `actors.read` and `actors.write` (the game's item found and
hidden under its look; a shot's damage and freeze), `gfx.world` (the looks and effects), `input.read` (the sword
button), `input.write` (an item of its own in the selector, `items.registerUsable`), `audio` (the show's sound),
`state.read` and `state.write` (Link's rupees read, an upgrade's cost paid), `storage` (the flags' reader hears a
save's load), `ui.window` and `ui.settings` (the debug page).

What other mods use of it is its shared code, `game/campaign-lib/src/items/` (in the campaign's package, vendored): they import it as
`@longshot/campaign-lib/items/<file>` and run it as their own. What it uses of the campaign's other libraries it imports the
same way (`@longshot/campaign-lib/data/read`, `flags/client`, `items/...`), each a
dependency in its mod.toml.

`Longshot.exe mod test game/mods/campaign-items` runs its tests with the campaign beside it (`test/campaign.ts`): Flame of Hope's
items played in the fake game. Out of the campaign (the mod's folder alone), those are skipped and the others run:
with no campaign (`test/alone.test.ts`), with a small campaign of its own (`test/fixture`), without the flags mod and
with it (`test/siblings.test.ts`, over the fixture), a campaign's own format prefix (`test/prefix.test.ts`), and the
structure's rules over made-up items (`test/review.test.ts`, `test/model.test.ts`).
