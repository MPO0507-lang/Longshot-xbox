# Mapmaking toolbox: Start

`system/campaign-start`: where a new playthrough of the campaign begins. An inline submod of the campaign,
anchored at its data folder: it reads `data/start/start.json` (`game/mods/campaign-start/docs/start.md`) of whichever campaign is
played. With no such file it skips nothing and takes Link nowhere; with no campaign it reads nothing and says so once.

**New here?** [docs/tutorial.md](docs/tutorial.md): move where and when a new game begins, and see it in the game.

- **The opening skipped**: its entry hands the game the start's `skip` events (`longshot/rules` skips, the same two
  Longshot's Skip opening skips) as soon as it starts, so a new game begun at once still skips them.
- **The beginning**: a new game loads the start's map at its arrival (the maps' content makes it the game's new-game
  map). Once the playthrough is in play there, the submod sets the campaign flag `:start.begun` (kept by the flags
  submod with the playthrough). A new game the game opened elsewhere is first taken there through the game's own
  travel (tried 5 times a playthrough; a travel the game refuses outright, as to a map that was not made, is given up
  at once and said in the log). While the playthrough's flags are not read (a mod's first frames, a load's, a flags
  mod that does not answer) the beginning waits: nothing is said or set.
- **The hour**: the start's `hour`, set once under a new playthrough's first load (the loading screen held, 4 s at
  most), or as it begins.
- **In one of the game's maps, an age, gifts** (start/2): `arrive` may name one of the game's own maps and a start
  position of it (the game's travel takes Link there after the game's own opening: no maps mod), `age` switches Link
  first (`player.setAge`), and `gives` are given once as the playthrough begins (`items.grant`, `player.set`).

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

Every sibling is optional (`"? <id> >= 0.1.0"` in `mod.toml`): the mod starts without any of them, and only what
reaches a missing one is off, said once in its log.

| Sibling | What it adds | Without it |
|---|---|---|
| none (truly alone) | The start's `skip` events handed to the game; a start with no `arrive`, or one in a game map, and its `age` and game items given need nothing else | - |
| **items** | A tier of the campaign's in the start's `gives` | Refused, naming the field and the mod to add (the game's items need no items mod) |
| **flags** | `:start.begun` kept with the playthrough: the beginning happens once, and a loaded save stays where it was saved | The beginning is kept nowhere: it plays again at each load (Link taken to the arrival, the clock set to `hour`), said once: `start: no flags mod keeps the beginning: it plays again at each load`. What waits for the beginning in other mods (the NPCs) does not wait |
| **maps** | The campaign's maps: the start's map is the one a new game loads, `arrive` is checked against its arrival points, and its game name is the maps' own rule (`mapName`, from the maps' shared code) | The game's own start. A start that names an `arrive` is refused, naming the field and the mod to add: `start/start.json at arrive: asks for an arrival in the campaign map "<map>": the maps mod (<id>) is not in this game`; one with only `skip` plays as before |

A flags mod that is in the game and stopped (a fault) is another case: the beginning waits, nothing is said or set.
**npcs** reads `begun(start)` (the shared code below): this mod does not reach it.

Its shared code, `game/campaign-lib/src/start/` (the campaign's package), is what the campaign uses of it: `start.ts` (the start's reader: the
content module makes the start's map the new game's) and `begun.ts` (`begun(start)`: the campaign's NPCs spawn only
once the playthrough has begun). Import it as `@longshot/campaign-lib/start/<file>`; a mod that calls `begun` reads the
flags, so it names `system/campaign-flags` in its dependencies ([the flags' README](../campaign-flags/README.md)).

A map's game name is the maps mod's to say: `mapName(id)` (`src/runtime.ts`) is the maps' shared `firstMapGameName`
(`@longshot/campaign-lib/maps/names`), not a copy of its rule. A map joined to others is named by its group's first map,
and the maps mod lays the start's group out from the start's map, so the start's map is always named by its own id.

The beginning's four waits (2 s of play before it begins, 5 travels tried, the first load held 4 s for the hour, a
travel given 30 s) are the start's data: its optional `waits` (`docs/start.md`), these values where it names none.

`Longshot.exe mod test game/mods/campaign-start` runs its tests: with Flame of Hope beside it (`test/start.test.ts`,
`test/campaign.ts`: skipped when the mod's folder is out of the campaign), and on its own with small campaigns of the
tests' (`test/fixture.test.ts`; `test/beginning.test.ts`: the beginning with each state of the flags; `test/siblings.test.ts`:
each sibling absent, and truly alone; `test/alone.test.ts`: no campaign).
