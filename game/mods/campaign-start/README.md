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

## The other mods it reaches

- **flags** (required): `:start.begun` is kept there. Without it the beginning is never marked: the skips still
  apply, the clock is left, and what waits for the beginning (the NPCs) waits.
- **maps**: the start's map is named as the maps mod names it (`mapName`, below), and the maps mod's content is what
  makes it the map a new game loads, and what checks `arrive` against the maps' arrival points. Without the maps mod
  there is no such map: the travel there is refused, said once a playthrough, and Link stays where the game began.
  `skip` and the mod's own start are not touched.
- **npcs** reads `begun(start)` (the shared code below): this mod does not reach it.

Its shared code, `game/campaign-lib/src/start/` (the campaign's package), is what the campaign uses of it: `start.ts` (the start's reader: the
content module makes the start's map the new game's) and `begun.ts` (`begun(start)`: the campaign's NPCs spawn only
once the playthrough has begun). Import it as `@longshot/campaign-lib/start/<file>`; a mod that calls `begun` reads the
flags, so it names `system/campaign-flags` in its dependencies ([the flags' README](../campaign-flags/README.md)).

A map's game name is computed by `mapName(id)` (`src/runtime.ts`): the maps submod's word and the map id's words,
until the maps submod's shared `mapGameName` replaces it. A map joined to others is named by its group's first map,
and the maps mod lays the start's group out from the start's map, so the start's map is always named by its own id.

`Longshot.exe mod test game/mods/campaign-start` runs its tests: with Flame of Hope beside it (`test/start.test.ts`,
`test/campaign.ts`: skipped when the mod's folder is out of the campaign), and on its own with small campaigns of the
tests' (`test/fixture.test.ts`; `test/beginning.test.ts`: the beginning with each state of the flags; `test/alone.test.ts`:
no campaign).
