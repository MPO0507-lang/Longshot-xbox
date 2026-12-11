# Mapmaking toolbox: Pickups

`system/campaign-pickups`, one of Longshot's Mapmaking toolbox system mods: the campaign's pickups
(`data/pickups/<id>/pickup.json`, format `flame.pickup/2`), items lying in its maps or at places of the game's own maps
(`at`), taken as the game's piece of heart is; and the game's own chests and items changed where they are (`takes`:
what one gives, its get box's words, a flag once opened; only what the file states). It is anchored at the campaign's `data/` (`anchor = "data"`).

**For another campaign.** The code names no pickup, item, map or flag: every pickup is the campaign's data
(`data/pickups/`), and a campaign with no `data/pickups` has none (the mod starts and does nothing; installed with no
campaign at all, it says so once in its log). The Goron's Bracelet, the Star Iron and the bottle by Zora's Domain's
pool named in these pages are Flame of Hope's pickups, there as examples. What is the code's own, the same for every
campaign: a pickup lies and is taken as the game's piece of heart (`Obj_Heart_Piece`, `src/declare.ts` `LYING`). The
names that hold `magicbean/flame-of-hope` are this copy's ids.

| | |
|---|---|
| content (`src/content.ts`) | each pickup a copy of the game's piece of heart, `Obj_<word>_<Id>` (`<word>` the word of this mod's id), with its item's model, pouch entry and get animations, and the campaign's texts |
| runtime (`src/runtime.ts`) | a taken copy swapped for the item it gives (`items.grant`, keyed: once a playthrough) and its flag set; a pickup that `appears` kept there by its lies flag; a pickup with `at` spawned at its place of a game map while Link is there at that age, not taken (its flag not set, its copy not in his pouch), and there by its `appears` flag (`actors.spawn`, `actors.read`), taken away otherwise |
| takes (`src/takes.ts`) | a chest or an item of the game's taken: its gift set as the game's reward for its place (`rules.rewards`), a copy given swapped for its item, its flag set as the place is checked (`items.checked`), and for a chest as the game's own open switch goes from 0 to 1 in a map (docs/pickup.md, "When a taken chest's flag is set") |
| presence (`src/presence.ts`) | a chest or an item of the game's taken that `appears`: taken away as its map loads (the loading screen held; `read.placements`, `actors.despawn`) while its flag is clear, there from the next load once it is set (docs/pickup.md, "There only once a flag is set") |
| entry (`src/main.ts`) | the pickups that give a tier drawn by a mesh told to the items submod (its export `lieAs`), which draws the tier's mesh over each copy lying in a map. This mod is the one that tells it (each call replaces what was told before): a campaign needs no glue of its own for it |

The maps lay the copies of the campaign maps' pickups by name (`game/campaign-lib/src/pickups/pickup.ts`:
`pickupItem`).

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

The mod reaches two others, the flags and the items, and names both optional (`"? <id> >= 0.1.0"`): with neither
it starts, and a pickup of one of the game's own items at a place of a game map lies there and is taken.

| Sibling | What it adds | Without it |
|---|---|---|
| flags (`system/campaign-flags`) | a pickup taken is kept as taken with the playthrough (`flag`); a pickup may wait for a flag (`appears`) | A pickup taken is given and does not lie there again at once (remembered until the next load), but nothing keeps it: **after a load it lies there again**. A pickup that `appears` on a campaign flag never does (the flag reads unset), nor a game chest taken that `appears`. No file is refused. Said once in the log: `flags is not here: ...`, and `pickups: no flags mod: a pickup taken lies there again after a load` (naming the pickups that wait for a flag) |
| items (`system/campaign-items`) | a pickup may give a tier of the campaign's items (`"gives": "rare-metal"`), lying in the tier's own look (this mod tells the items which copies lie in a tier's mesh: its export `lieAs`) | A pickup of the game's own item (`"gives": "Item_Bottle"`) is made, lies and is taken as ever. **A pickup that gives a tier is refused by name** as the game starts: `pickups/<id>/pickup.json at gives: asks for the tier "rare-metal" (...): the items mod (<its id>) is not in this game`. The campaign's items are not read. Said once: `items is not here: a pickup that gives a campaign tier, and a tier's look on one lying is off` |
| maps | a pickup lying in one of the campaign's own maps (an empty `pickup = "<id>"` of the map's scene: the maps mod lays it) | This mod does not reach the maps mod. Without it there are no campaign maps: only a pickup with `at` (a place of a game map) lies anywhere |

The items mod in the game and refusing or stopped: the pickups lie in the game's look, said once
(`pickups: the items' looks not told what lies`), never a fault of this mod's.

What the start refuses, in words, with the file and the field (`game/campaign-lib/src/pickups/pickup.ts`): a
field the structure does not have, two pickups of one id or of one flag, a pickup whose lies flag (`<Id>Lies`) is
another's flag, two files taking one placement, a `takes` with `at`, or whose `appears` is its own `flag`, or with words of ours and no
`gives`, a `gives` in lower case that is no tier of the campaign's items (or any tier at all when the items
mod is not in the game), an `at` in one of the campaign's own
maps, a file that is not JSON. (`Longshot.exe mod check` does not read a campaign's data: these are said as the game
starts, in its log, and by the mod's tests.)

Permissions (why each: the campaign's `REVISIT.md`): `content.add` (each pickup made an item of the game),
`items.read` and `items.grant` (the copy in the pouch seen, taken back, the item given), `actors.spawn` and
`actors.read` (a pickup set at its place of a game map, and taken away), `state.read` (the map and Link's age, the
flags), `state.write` (the game's rewards: what a chest of the game's it `takes` gives), `storage` (the flags' reader
hears a save's load).

What other mods use of it is its shared code, `game/campaign-lib/src/pickups/` (in the campaign's package, vendored): they import it as
`@longshot/campaign-lib/pickups/<file>` and run it as their own. What it uses of the campaign's other libraries it imports the
same way (`@longshot/campaign-lib/data/read`, `flags/client`, `items/...`), each a
dependency in its mod.toml.

`Longshot.exe mod test game/mods/campaign-pickups` runs its tests: with no campaign (`test/alone.test.ts`), with a small campaign of
its own (`test/fixture`: a bottle at a place of a game map; `test/fixture.test.ts`, `test/review.test.ts`), the game's
chests taken (`test/fixture-takes`, `test/takes.test.ts`), without
each sibling and truly alone (`test/siblings.test.ts`, with `test/fixture-tier`: a pickup that gives a tier), and with
Flame of Hope beside it (`test/pickups.test.ts`, `test/campaign.ts`; skipped out of the campaign). The campaign's own
tests play its pickups taken (`test/pickups.test.ts` and `test/quests.test.ts` at its root: the bracelet and the star
iron).
