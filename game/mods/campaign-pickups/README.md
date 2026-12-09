# Mapmaking toolbox: Pickups

`system/campaign-pickups`, one of Longshot's Mapmaking toolbox system mods: the campaign's pickups
(`data/pickups/<id>/pickup.json`, format `flame.pickup/1`), items lying in its maps or at places of the game's own maps
(`at`), taken as the game's piece of heart is. It is anchored at the campaign's `data/` (`anchor = "data"`).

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
| entry (`src/main.ts`) | the pickups that give a tier drawn by a mesh told to the items submod (its export `lieAs`), which draws the tier's mesh over each copy lying in a map |

The maps lay the copies of the campaign maps' pickups by name (`game/campaign-lib/src/pickups/pickup.ts`:
`pickupItem`). It needs the flags submod (`appears` and `flag` are campaign flags, kept with the playthrough) and the
items submod (a pickup may give one of the campaign's tiers).

What the start refuses, in words, with the file and the field (`game/campaign-lib/src/pickups/pickup.ts`): a
field the structure does not have, two pickups of one id or of one flag, a pickup whose lies flag (`<Id>Lies`) is
another's flag, a `gives` in lower case that is no tier of the campaign's items, an `at` in one of the campaign's own
maps, a file that is not JSON. (`Longshot.exe mod check` does not read a campaign's data: these are said as the game
starts, in its log, and by the mod's tests.)

Permissions (why each: the campaign's `REVISIT.md`): `content.add` (each pickup made an item of the game),
`items.read` and `items.grant` (the copy in the pouch seen, taken back, the item given), `actors.spawn` and
`actors.read` (a pickup set at its place of a game map, and taken away), `state.read` (the map and Link's age, the
flags), `storage` (the flags' reader hears a save's load).

What other mods use of it is its shared code, `game/campaign-lib/src/pickups/` (in the campaign's package, vendored): they import it as
`@longshot/campaign-lib/pickups/<file>` and run it as their own. What it uses of the campaign's other libraries it imports the
same way (`@longshot/campaign-lib/data/read`, `flags/client`, `items/...`), each a
dependency in its mod.toml.

`Longshot.exe mod test game/mods/campaign-pickups` runs its tests: with no campaign (`test/alone.test.ts`), with a small campaign of
its own (`test/fixture`: a bottle at a place of a game map; `test/fixture.test.ts`, `test/review.test.ts`), and with
Flame of Hope beside it (`test/pickups.test.ts`, `test/campaign.ts`; skipped out of the campaign). The campaign's own
tests play its pickups taken (`test/pickups.test.ts` and `test/quests.test.ts` at its root: the bracelet and the star
iron).
