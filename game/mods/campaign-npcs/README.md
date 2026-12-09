# Mapmaking toolbox: NPCs

`system/campaign-npcs`, one of Longshot's Mapmaking toolbox system mods: the campaign's NPCs (`data/npcs/<id>/npc.json`,
format `flame.npc/2`: game/mods/campaign-npcs/docs/npc.md). It is anchored at the campaign's `data/` (`anchor = "data"`), so another
campaign can carry it over its own `data/npcs`.

**New here?** [docs/tutorial.md](docs/tutorial.md): an NPC of your own, from nothing to talking to it in the game (its look, its file, placed with the debug page, its words, a walk to a second place).

| | |
|---|---|
| content (`src/content.ts`, `src/declare.ts`) | each NPC a copy of its look (the game's plain `Npc_Hylia_001_Adult` with the look's body) in every map of its day; in a game map placed and scheduled there (the game walks it); each with a dialog talking through its dialog's talk (`talkRow`: the row the campaign's dialogs make) |
| runtime (`src/runtime.ts`) | a copy the game keeps by a schedule (in a game map, or a plain day in a campaign map) taken away while its NPC's day has it in another map |
| `src/present.ts` | in the campaign's own maps, each copy spawned at its place by the hour (once the playthrough is at the start's beginning), turned to its facing, its pose held; made again when the game takes it away |
| `src/walks.ts` | a copy walked between its places, round its path, out of the map: the game's path over the navmesh, a drawn path, a straight line |
| `src/react.ts` | an NPC's reaction to an item shown or a carriable brought (the items and quests mods' events) |
| `src/sounds.ts` | a place's work sound on the copy while it stands there |
| `src/spots.ts` | a spot between the data (a map's own metres) and the game (a campaign map lifted, moved and turned to its place) |
| debug page | "Mapmaking toolbox: NPCs": each one's look and where it is now, Ground (its spot against the navmesh) and Place here (Link's spot as its data's line) |

**Names.** The copies are this submod's content, so their names are its own: the id `<GameId><k>` (`Smith0`, the k-th
map of the NPC's day), the game name `Npc_M<word>_<GameId><k>` (`copyGameName`; the word the FNV-1a of
`system/campaign-npcs`), and from another mod `system/campaign-npcs:Smith0` (`copyRef`, which
`actors.list`'s `file` takes): `game/campaign-lib/src/npcs/names.ts`.

**Shared code** (`game/campaign-lib/src/npcs/`, in the campaign's package, vendored): an NPC read (`npc.ts`: its day, the action at an hour, the
flags its `while` reads), the catalog (`catalog.ts`: `readNpcs`, a hider's spots, each NPC's copies), the names
(`names.ts`), where the NPCs are now (`present.ts`: `spotNow`, `presentNow` the copies in Link's map as the game lists
them, `copyHere`, `whereNow`) and an NPC's voice (`voice.ts`: `speak`). The campaign's dialogs, quests, scenes and
minigames import them as `@longshot/campaign-lib/npcs/<file>` and run them as their own; a mod that
does names this submod and the data, items, maps and seeks libraries (what its shared files import) in its
dependencies.

**Docs.** [docs/npc.md](docs/npc.md): the format, field by field, Moves, what is done and not yet, and "In a campaign
of your own" (what it needs beside it, what you replace). [docs/tutorial.md](docs/tutorial.md): an NPC from nothing.
[schemas/npc.schema.json](schemas/npc.schema.json): the format for an editor (a data file may name it: `"$schema"`).

**Tests.** `Longshot.exe mod test game/mods/campaign-npcs` runs them. With the campaign beside it (`test/campaign.ts`):
`test/npcs.test.ts`, Flame of Hope's own NPCs (skipped where the mod is alone). With no campaign: `test/alone.test.ts`.
With a small campaign of its own (`test/fixture`): `test/fixture.test.ts`, and `test/runtime.test.ts`, the days Flame
of Hope does not have (joined and turned maps, a map of the game's, a day that goes on to a scheduled map, a copy the
game refuses, a walker reacting). `test/data.test.ts`: the reader's top of a file. The NPCs' talks are the campaign's
tests (`test/talks.test.ts`).
