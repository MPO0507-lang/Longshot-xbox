# Mapmaking toolbox: NPCs

`system/campaign-npcs`, one of Longshot's Mapmaking toolbox system mods: the campaign's NPCs (`data/npcs/<id>/npc.json`,
format `flame.npc/4`: game/mods/campaign-npcs/docs/npc.md), and the characters the game placed that a file takes (`takes`). It is anchored at the campaign's `data/` (`anchor = "data"`), so another
campaign can carry it over its own `data/npcs`.

**New here?** [docs/tutorial.md](docs/tutorial.md): an NPC of your own, from nothing to talking to it in the game (its look, its file, placed with the debug page, its words, a walk to a second place).

| | |
|---|---|
| content (`src/content.ts`, `src/declare.ts`) | each NPC a copy of its look (the game's plain `Npc_Hylia_001_Adult` with the look's body) in every map of its day; in a game map placed and scheduled there (the game walks it); each with a dialog talking through its dialog's talk (`talkRow`: the row the campaign's dialogs make) |
| content, taken characters (`src/declare.ts` `declareTaken`) | a character the game placed, taken where it stands (`takes`): no copy, no placement; its name (`text` on its game label) and its whole day (`path`, `schedule` at its placement; its own talk copied to the day by Longshot, or `keepTalk` on a Longshot without the copy) when its file gives them; its placement moved (`place`), a place of its game day moved and its walked path made anew (`changes`): one placement patch of the map's static file (`takenPlacements`, `content.patch`); nothing else. Its talk is bound by the dialogs mod |
| runtime (`src/runtime.ts`) | a copy the game keeps by a schedule (in a game map, or a plain day in a campaign map) taken away while its NPC's day has it in another map |
| `src/present.ts` | in the campaign's own maps, each copy spawned at its place by the hour (once the playthrough is at the start's beginning), turned to its facing, its pose held; made again when the game takes it away |
| `src/walks.ts` | a copy walked between its places, round its path, out of the map: the game's path over the navmesh, a drawn path, a straight line |
| `src/react.ts` | an NPC's reaction to an item shown or a carriable brought (the items and quests mods' events) |
| `src/sounds.ts` | a place's work sound on the copy while it stands there |
| `src/spots.ts` | a spot between the data (a map's own metres) and the game (a campaign map lifted, moved and turned to its place) |
| event `here`, export `here()` | the NPCs spawned where Link is (and the taken characters there, their game actors), `{ keys: { <npc id>: <actor key> } }`: told at each change (`system/campaign-npcs:here`), and answered to a mod that starts later. The scenes mod hears it, so a shot finds its NPC's actor: no glue of a campaign's own |
| debug page | "NPCs": each one's look and where it is now, Ground (its spot against the navmesh) and Place here (Link's spot as its data's line); Take this one (the game's character Link looks at, as an npc.json that takes it, and its dialog's skeleton) |
| `tools/take.py` | a game character's npc.json from `mod catalog --maps`'s files, and its own day as `day` rows (`game-day.json`: your game's, kept out of git) |

**Names.** The copies are this submod's content, so their names are its own: the id `<GameId><k>` (`Smith0`, the k-th
map of the NPC's day), the game name `Npc_M<word>_<GameId><k>` (`copyGameName`; the word the FNV-1a of
`system/campaign-npcs`), and from another mod `system/campaign-npcs:Smith0` (`copyRef`, which
`actors.list`'s `file` takes): `game/campaign-lib/src/npcs/names.ts`.

**Shared code** (`game/campaign-lib/src/npcs/`, in the campaign's package, vendored): an NPC read (`npc.ts`: its day, the action at an hour, the
flags its `while` reads), the catalog (`catalog.ts`: `readNpcs`, a hider's spots, each NPC's copies), the names
(`names.ts`), where the NPCs are now (`present.ts`: `spotNow`, `presentNow` the copies in Link's map as the game lists
them, `copyHere`, `whereNow`) and an NPC's voice (`voice.ts`: `speak`). The campaign's dialogs, quests, scenes and
minigames import them as `@longshot/campaign-lib/npcs/<file>` and run them as their own; a mod that
does names this submod as an optional dependency.

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

Every sibling is optional (`"? <id> >= 0.1.0"` in `mod.toml`): the mod makes and keeps its NPCs without any of them,
and only what reaches a missing one is off, said once in its log (`<sibling> is not here: <feature> is off`). An NPC
that ASKS for a missing sibling is refused by name as the game starts.

| Sibling | What it adds | Without it | Refused without it |
|---|---|---|---|
| none (truly alone) | NPCs in the game's own maps: each a copy of its look, placed and walked by the game's schedule, taken away while its day has it elsewhere; the debug page | - | - |
| **maps** | NPCs in the campaign's own maps: spawned by the hour where the maps mod laid each map, walked between places and maps | The game's maps only; no map of the campaign's is read | An NPC with a place of its day in a map of the campaign's (a lower-case id): `<file> at day: asks for a place of its day in the campaign map "<id>" ...: the maps mod (<id>) is not in this game` |
| **flags** | An action's `while`, a reaction's `set`, the beginning (`:start.begun`) | Every `while` reads its flag unset; a reaction sets nothing; the NPCs wait for no beginning | - |
| **start** | The NPCs of the campaign's maps spawn once the playthrough is at its beginning | They spawn at once | - |
| **minigames** | A hider's spots (a day's `{ "hide": "<seek>" }`); a talk that starts a round (`talk.minigame`) | No seek is read; nobody hides | An NPC whose day hides in a seek, or whose `talk` names a minigame |
| **shops** (not a dependency: named by the data alone) | A keeper's sale (`talk.shop`), run by the shops and dialogs mods | - | An NPC whose `talk` names a shop |
| **dialogs** (not a dependency: asked by its presence alone) | An NPC's talk and show (its `dialog.json`: the rows the dialogs mod makes); a taken character's talk, bound by the dialogs mod; then a day of ours needs no `keepTalk` | A copy stands and walks, and says nothing (its copy given no talk, said once); a taken character keeps its own talk, copied to its day by Longshot (or its day given `keepTalk`, below) | - |
| Longshot's `content.schedule.copyTalk` (`has()`) | A taken character's own talk copied to the places and the walk of a day of ours its game day has no words for: nothing refused | `keepTalk` asked instead (below): Longshot refuses the day, and the mod's content, where his talk would not answer | - |
| Longshot's `content.schedule.keepTalk` (`has()`) | Without the copy: a taken character's day of ours with its own talk kept | - | A taken character's `day` with no dialog of ours bound, on a Longshot with neither: `<file>: a "day" for <actor> needs a dialog ...` |
| **items**, **quests** (their events alone) | A reaction (`reacts`) to an item shown (the items mod tells it) or a carriable brought (the quests mod tells it) | No reaction to what the missing one tells | An NPC with `reacts` when neither mod is in the game |

The pickups and shops mods are no longer dependencies: the mod never called them (the maps' reader reads what they
lay, when they are there).

**Docs.** [docs/npc.md](docs/npc.md): the format, field by field, Moves, what is done and not yet, and "In a campaign
of your own" (what it needs beside it, what you replace). [docs/tutorial.md](docs/tutorial.md): an NPC from nothing.
[schemas/npc.schema.json](schemas/npc.schema.json): the format for an editor (a data file may name it: `"$schema"`).

**Tests.** `Longshot.exe mod test game/mods/campaign-npcs` runs them. With the campaign beside it (`test/campaign.ts`):
`test/npcs.test.ts`, Flame of Hope's own NPCs (skipped where the mod is alone). With no campaign: `test/alone.test.ts`.
Each sibling absent and truly alone (`test/fixture-town`, an NPC of the game's own map): `test/siblings.test.ts`.
With a small campaign of its own (`test/fixture`): `test/fixture.test.ts`, and `test/runtime.test.ts`, the days Flame
of Hope does not have (joined and turned maps, a map of the game's, a day that goes on to a scheduled map, a copy the
game refuses, a walker reacting). `test/data.test.ts`: the reader's top of a file. `test/takes.test.ts` with `test/fixture-taken`: the characters the
game placed, taken (the reader's refusals, a version-2 file unchanged, the outputs only what the files state, told
where Link is, truly alone, the debug page's Take this one). `python3 -I test/test_take.py`: `tools/take.py` over a
made-up catalog. The NPCs' talks are the campaign's
tests (`test/talks.test.ts`).
