# Mapmaking toolbox: Battles

`system/campaign-battles`, one of Longshot's Mapmaking toolbox system mods: the campaign's battles, its enemies
(`data/enemies/<id>/enemy.json`, format `flame.enemy/2`: game/mods/campaign-battles/docs/enemy.md) and its encounters
(`data/encounters/<id>/encounter.json`, format `flame.encounter/1`: game/mods/campaign-battles/docs/encounter.md). It is anchored at the
campaign's `data/` (`anchor = "data"`), so another campaign can carry it over its own enemies and encounters. It was
the campaign root's `src/battles` until 2026-12-04.

**For another campaign.** The mod holds no enemy and no encounter: it plays the ones of the campaign it is played with.
A campaign brings `data/enemies/<id>/` (an `enemy.json`, its meshes, clips and sounds) and `data/encounters/<id>/`
(an `encounter.json`); either folder may be missing, and with no campaign at all the mod starts, reads nothing and says
so once. The names in these pages (the Cinder Golem, the Grave Stalfos, the Forge's Guardian, the Cinder Hall, the
flags `:FlameBladeForged` and `:GuardianDown`) are Flame of Hope's, given as examples: yours take their place. Beside
it the mod wants the flags mod (an encounter's `requires`, its wins), the maps mod (an arena in a map of the
campaign's), the items mod (a prize that is an item of the campaign's) and the HUD mod (its line); an encounter in a
map of the game's, with the game's enemies and a prize of rupees, needs only the flags mod. A mistake in the data is
said at the game's start, with its file and the place in it (the content module fails: `game.content.error` in a test
over a fixture campaign, `test/fixture.test.ts`); `mod check` does not read a campaign's data.

| | |
|---|---|
| content (`src/content.ts`, `src/declare.ts`) | each enemy of the campaign a copy of its game enemy, or of its carrier for an own enemy (`"from": "own"`: `DEFAULT_CARRIER`, `Enemy_Stalfos`, unless it names one), with its own life (`Enemy_<word>_<GameId>`, spawned as `:<GameId>`), the encounters checked against them |
| runtime (`src/runtime.ts`) | an encounter started when Link walks into its arena (its `requires` set, not won unless it `repeat`s; where the maps mod laid its map, once the playthrough's flags are read), its waves spawned; a campaign enemy's mesh drawn over its game enemy (its look hidden), its moves run (`src/moves.ts`: each a list of steps, data of its enemy.json: aim, ring, wait, anim, clip, pose, sound, leap, dash, hit, spawn, guard), body clips and sounds (`src/sounds.ts`) played, its cues' sounds on its clips' marks and its animation states' times; an own enemy's carrier's own blows made harmless; won when the last wave is down: its prize given, its flags set, its wins counted in the campaign flag `:won.<id>`; lost when Link falls or leaves the map |
| HUD (`src/ui.tsx`) | a line while a battle is on: the wave, the foes left (in English: `Wave 1 / 2   2 left`) |
| debug page | "Mapmaking toolbox: Battles": each encounter's wins, Start / Stop, how the last battle ended, the ground under Link |

**Shared code** (`game/campaign-lib/src/battles/`, in the campaign's package, vendored): the readers of an enemy (`enemy.ts`), an encounter
(`encounter.ts`) and an enemy's body clips (`bones.ts`), and the catalog (`catalog.ts`: `readBattles`,
`readBattlesSpread`, `checkClips`, `spawnType`, `wonFlag`). The campaign imports them as
`@longshot/campaign-lib/battles/<file>` for its debug page's flags, and tests them over its own enemies
(`test/enemies.test.ts`: a submod's tests import nothing outside its folder). It uses the package's data reader, the
flags', the HUD's and the maps' clients, the items' purse and the rig player (`data/`, `flags/`, `hud/`, `maps/`,
`items/`, `rigs/`), each vendored; its dependencies are the mods behind them: flags, hud, items and maps.

**Tests.** With no campaign beside it (the mod's folder alone): `test/alone.test.ts` (no campaign: it starts and reads
nothing), `test/fixture.test.ts` (a small campaign of its own, `test/fixture`), `test/runtime.test.ts` (the runtime
over `test/fixture-arena`, the flags and maps mods stood in: an arena in a joined map, an enemy's stats, a thrown
thing, the flags after a load, the waves' count), `test/checks.test.ts` (what the readers refuse; `test/fixture-twins`)
and `test/steps.test.ts` (the step runner, the reader's refusals, the cues, an own enemy). With Flame of Hope beside it
(`test/campaign.ts`; skipped alone): `test/battles.test.ts`, its two encounters played over the fake game.
`Longshot.exe mod test game/mods/campaign-battles` runs them all.
