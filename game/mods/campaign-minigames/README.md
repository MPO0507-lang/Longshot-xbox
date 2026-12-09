# Mapmaking toolbox: Minigames

`system/campaign-minigames`, one of Longshot's Mapmaking toolbox system mods: the campaign's minigames, the dive games
(`data/minigames/<id>/minigame.json`, format `flame.minigame/1`: game/mods/campaign-minigames/docs/minigame.md) and the hide-and-seek games
(`data/seeks/<id>/seek.json`, format `flame.seek/1`: game/mods/campaign-minigames/docs/seek.md; the seeks submod until 2026-12-04). It is anchored at the
campaign's `data/` (`anchor = "data"`), so another campaign can carry it over its own `data/minigames`.

**For another campaign.** The mod holds no minigame and no seek: it plays the ones of the campaign it is played with
(`data/minigames/<id>/`, `data/seeks/<id>/`; either folder may be missing, and with no campaign at all it starts,
reads nothing and says so once). The names in these pages (the Ember Pool Dive, Nessa the diver, the Sun Pearl, the
kids of Emberfall, the Ember Mine) are Flame of Hope's, given as examples: yours take their place. Beside it the mod
wants the flags mod (the wins, a seek's spots: without it nothing is kept), the maps mod (a minigame measured from a
map of the campaign's; the round's music), the items mod (a prize that is an item of the campaign's) and the HUD mod
(its line); a round is offered by a host's talk through the dialogs and NPCs mods, or started from the debug page
with neither. A mistake in the data is said at the game's start, with its file and the place in it: by the mod's own
start (its log, and the mod does not run) and by the content of the mods that read the minigames too (the dialogs
mod: `game.content.error` in a test); `mod check` does not read a campaign's data.

**New here?** [docs/tutorial.md](docs/tutorial.md): a minigame of your own, from nothing to a round won in the game (started from the debug page, then by its host's question).

| | |
|---|---|
| runtime (`src/dive.ts`) | the dive game's round: the fee paid (given back when the game makes none of its targets), its targets set out (or thrown out by its host: the camera on the pool, Link held still), each one the game removes counted (also one it removes while the others are still thrown out), won when none is left in time, lost when the clock runs out (it stands still while the game is paused) or Link leaves the map; a win's prize given (or, when its host's talk tells it: owed in `:prize.<id>` and handed on by the event `won`, the dialogs submod's hosts listed in this submod's registry `tellers`), the wins counted in the campaign flag `:wins.<id>` |
| hide-and-seek (`src/seeks.ts`) | a few times a second in play, once the playthrough's flags are read, each seek whose `requires` are set picks its hiders' spots (once a playthrough, none twice), holds each hider not found yet at its spot (the campaign flag `Hides_<seek>_<npc>_<k>`) and, every hider found, gives the seek's gifts and sets its flags. Where a hider stands is the NPCs': they read the seek through `game/campaign-lib/src/minigames/seek.ts` and place the hider through its day |
| HUD (`src/ui.tsx`) | a line while a round is on: picked up / total, seconds left |
| debug page | "Mapmaking toolbox: Minigames": each minigame's wins and next prize, why a round cannot start now, Start / Stop, how the last round ended |
| export `startRound(id, host?)` | a round started for another mod: the campaign's talk, after a yes to its host's question, naming the key of the host's actor where Link is (the campaign's NPCs are the campaign's); `null` once it is on, else why not |

A minigame's targets are measured from its map's scene origin: the submod asks the maps submod where each map lies
(its export `laid`). It declares no content: its targets are the game's actors, by name.

**Shared code** (`game/campaign-lib/src/minigames/`, in the campaign's package, vendored): the seek reader and its flag names (`seek.ts`, imported by
the NPCs and the campaign), a minigame's reader (`minigame.ts`) and the catalog
(`catalog.ts`: `readMinigames`, `winsFlag`, `MINIGAMES_MOD` and the export's type `MinigamesLib`). The campaign
imports them as `@longshot/campaign-lib/minigames/<file>` for its NPCs' talks (a talk's minigame, its
fee) and its debug page's flags; a mod that does names this submod, and the data and items libraries, in its
dependencies.

The mods it calls or whose content it gives are flags, hud, items and maps; its manifest also names pickups, shops
and start, which it does not use (they were needed by its tests before the shared code was a vendored package).

**Tests.** With no campaign beside it (the mod's folder alone): `test/alone.test.ts` (no campaign: it starts and reads
nothing), `test/fixture.test.ts` (a small campaign of its own, `test/fixture`: a round from the debug page, its prize
given at once), `test/runtime.test.ts` (rounds and a seek over `test/fixture-rounds`, the flags, maps, HUD and dialogs
mods stood in, a round started as a talk starts one: a thrown target gone early, the HUD's line, the clock in a pause,
the fee back, a prize still owed, a seek's gifts given once) and `test/checks.test.ts` (what the seeks' reader
refuses). With Flame of Hope beside it (`test/campaign.ts`; skipped alone): `test/minigames.test.ts`, the Ember Pool
Dive's rounds. `Longshot.exe mod test game/mods/campaign-minigames` runs them all.
