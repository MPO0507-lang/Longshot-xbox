# Mapmaking toolbox: Minigames

`system/campaign-minigames`, one of Longshot's Mapmaking toolbox system mods: the campaign's minigames, the dive games
(`data/minigames/<id>/minigame.json`, format `flame.minigame/2`: game/mods/campaign-minigames/docs/minigame.md; `way: "game"`, one of the game's own minigames with its prizes changed in place) and the hide-and-seek games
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
| the game's own minigames (`src/game.ts`) | a file of `way: "game"`: each prize it states handed to the game at the start as a reward of the game's own (Longshot's `rules.rewards` by what an event gives, in the minigame's map, from its host's placement when named). Rewards are shared by several mods, a place one mod's: a prize another mod has, or every one while a randomizer holds the rewards alone, stays the game's, said in the log |
| HUD (`src/ui.tsx`) | a line while a round is on: picked up / total, seconds left |
| debug page | "Minigames": each minigame's wins and next prize, why a round cannot start now, Start / Stop, how the last round ended |
| export `startRound(id, host?)` | a round started for another mod: the campaign's talk, after a yes to its host's question, naming the key of the host's actor where Link is (the campaign's NPCs are the campaign's); `null` once it is on, else why not |

A minigame's targets are measured from its map's scene origin: the submod asks the maps submod where each map lies
(its export `laid`). It declares no content: its targets are the game's actors, by name.

**Shared code** (`game/campaign-lib/src/minigames/`, in the campaign's package, vendored): the seek reader and its flag names (`seek.ts`, imported by
the NPCs and the campaign), a minigame's reader (`minigame.ts`) and the catalog
(`catalog.ts`: `readMinigames`, `winsFlag`, `MINIGAMES_MOD` and the export's type `MinigamesLib`), and the game
minigames' reader (`game.ts`: `readGameMinigames`, this mod's alone). The campaign
imports them as `@longshot/campaign-lib/minigames/<file>` for its NPCs' talks (a talk's minigame, its
fee) and its debug page's flags; a mod that does names this submod as an optional dependency.

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

Every sibling is optional (`"? <id> >= 0.1.0"` in `mod.toml`): the mod reads its minigames and seeks and plays its
rounds without any of them, and only what reaches a missing one is off, said once in its log (`<sibling> is not here:
<feature> is off`). A minigame or a seek that ASKS for a missing sibling is refused by name as the mod starts.

| Sibling | What it adds | Without it | Refused without it |
|---|---|---|---|
| none (truly alone) | Rounds measured from where Link stands or in a map of the game's own: the fee, the targets set out or thrown, the clock, prizes of the game's items and rupees, the win and lose sounds, the debug page | - | - |
| **flags** | A minigame's `requires`, its wins (`:wins.<id>`: which prize comes next), a prize owed to its host's talk (`:prize.<id>`); a seek's spots, who is found, its done flag | Wins are not counted (every win gives the first prize), a prize is given at once by the round (nothing keeps it owed), a minigame that `requires` a campaign flag never starts; the seeks are off (`seeks: no flags mod keeps a hider's spot nor who is found: the seeks are off`) | - |
| **hud** | The round's line over the game (picked up / total, seconds left) | No line; the round is played the same | - |
| **maps** | A round measured from a map of the campaign's (where the maps mod laid it); a round's `music` in the map's music's place | Rounds in the game's maps and from where Link stands; no music of the round's own | A minigame whose `map` is a map of the campaign's (a lower-case id): `<file> at map: asks for a round in the campaign map "<id>" ...: the maps mod (<id>) is not in this game` |
| **items** | Prizes and a seek's gifts that are the campaign's own items (a tier by its id); a seek's `has` of a tier | The campaign's items are not read; the game's own items and rupees | A minigame whose `prizes`, or a seek whose `gives` or `has`, names a tier (a lower-case id) |

What reaches this mod (each optional on its side too): the **dialogs** mod starts a round (`startRound`) and tells a
prize in its host's talk; the **npcs** mod places a seek's hiders (it reads the seeks through the shared code). The
manifest no longer names pickups, shops and start: it never used them.

**Tests.** With no campaign beside it (the mod's folder alone): `test/alone.test.ts` (no campaign: it starts and reads
nothing), `test/fixture.test.ts` (a small campaign of its own, `test/fixture`: a round from the debug page, its prize
given at once), `test/runtime.test.ts` (rounds and a seek over `test/fixture-rounds`, the flags, maps, HUD and dialogs
mods stood in, a round started as a talk starts one: a thrown target gone early, the HUD's line, the clock in a pause,
the fee back, a prize still owed, a seek's gifts given once) `test/siblings.test.ts` (each sibling absent, a minigame that asks for one refused, truly alone; `test/fixture-tier`),
`test/game.test.ts` (the game's own minigames changed in place, over `test/fixture-game`: their prizes as the game's
rewards, the file's checks, a randomizer holding the rewards) and `test/checks.test.ts` (what the seeks' reader
refuses). With Flame of Hope beside it (`test/campaign.ts`; skipped alone): `test/minigames.test.ts`, the Ember Pool
Dive's rounds. `Longshot.exe mod test game/mods/campaign-minigames` runs them all.
