# Start (`flame.start/2`)

How a new game of the campaign starts: the game's one-shot events (cutscenes) it skips, and where it begins. One
file, `data/start/start.json`; without it nothing is skipped and Link begins where the game puts him.

The example is Flame of Hope's: it skips the game's opening, its intro video, and begins in its map `emberfall`, at
the arrival point `Gate`, at nine in the morning. In a campaign of your own, `arrive` names one of your maps.

```json
{
  "format": "flame.start/2",
  "skip": ["Opening_Introduction", "Opening_LoadingKokiriForest"],
  "arrive": "emberfall:Gate",
  "hour": 9
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"flame.start/2"` | required | The structure and its version (a version 1 file reads the same) |
| `skip` | list of 0 to 16 event names | `[]` | The game's one-shot events skipped while the campaign is played, by the game's own names, each once |
| `arrive` | `"<map>:<arrival>"`, or `"<GameMap>[:<StartPos>]"` | none | Where a new game begins: one of the campaign's maps (`data/maps/<id>`, lower case) and an arrival point of its scene, which the maps mod checks against the maps' arrival points as the game starts; or one of the game's own maps by its name (a capital first, `KakarikoVillage`, either age's file) and one of its own start positions (none: its first entrance), which needs no maps mod: see "In one of the game's maps" below |
| `age` | `"child"` or `"adult"` | the game's | Link's age as the playthrough begins: the game's own age switch (`player.setAge`, the Debug tab's Switch age: the map loads again for that age), asked before the arrival is reached. Link already that age: nothing is done |
| `gives` | list of 1 to 16 `{ item, count, rupees }` | nothing | What Link is given as the playthrough begins, once (kept with `:start.begun`): an item of the game's by its name (`Item_Bottle`) or a tier of the campaign's by its id (asks for the items mod), `count` of it (1), and/or rupees (up to his wallet) |
| `hour` | 0 up to 24, not 24 itself (`9.5`: half past nine) | the game's | The hour a new playthrough begins at: the game's clock set once, under its first load's screen (held with `game.holdMap` until the clock is there), so the start's map fades in at that hour. Flame of Hope begins at 9, the morning its maps are lit for |

| `waits` | object, each field optional | the values beside | The beginning's waits, for a campaign whose opening needs others: `begin` (seconds of play before the playthrough begins, 0 to 60: `2`), `tries` (travels to the arrival tried when the game opened a new game elsewhere, 1 to 20: `5`), `hour` (seconds the first load is held for the hour at most, 0 to 10, the game lets a hold go after 10: `4`), `arrive` (seconds a travel waits for its map, 1 to 120: `30`) |

`arrive` in a campaign map asks for the maps mod (it makes the campaign's maps): in a game without it a start that
names one is refused, naming the field and the mod to add. An arrival in one of the game's own maps does not. Without the flags mod the beginning is kept nowhere and plays again
at each load. The mod's [README](../README.md) has the table.

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked at the start | Done: the shared package's `start/start.ts` (`game/campaign-lib/src/start/`) |
| Each event handed to the game as a skip (`longshot/rules`' `skips.add`, under `state.write`): while it is the latest event a sequence asked for, its timelines do not start and its script takes its own branch for a skip, as Longshot's Skip opening does | Done: `game/mods/campaign-start/src/runtime.ts`; tested in the fake game (`game.skips`, `game.requestEvent`) |
| `arrive`: its map is the one a new game loads, at that arrival point (Longshot's `content.map` `newGame: "<arrival>"`), in place of Kokiri Forest: the game's opening opens the map there as a travel's arrival does, Link drawn behind his own camera, with no travel after (no second load). Once the playthrough has been in play 2 s in that map, the campaign flag `:start.begun` says it began (kept by the flags mod with the playthrough), so a loaded save stays where it was saved and the NPCs spawn. A new game that opened elsewhere (an older Longshot, which opens the map at the game's pick) is taken to the arrival with the game's travel (up to 5 tries a playthrough). While the playthrough's flags are not read, it waits | Done: `game/mods/campaign-maps/src/content.ts`, `game/mods/campaign-start/src/runtime.ts`; in the game with Flame of Hope (2026-12-02), a new game from no save opens in Emberfall at its Gate, no teleport |
| `hour`: the game's clock set as a new playthrough's first load ends, its loading screen held until then (`game.holdMap`, at most 4 s; else set as it begins, the beginning's flag set), through Longshot's `game.setTime` (the game's own `ExecuteWmSetTime`, which Longshot's debug Cheats page sets the hour by); the day then runs at the game's own pace (12 minutes) | Done: `setHour` (`game/mods/campaign-start/src/runtime.ts`); tested in the fake game (the clock read 3 → 9); in the game: a new game's clock at 9 |
| `arrive` in one of the game's maps, `age`, `gives` (version 2): the age switched (`player.setAge`), the game's travel to the map's start position, the gifts given once (`items.grant`, `player.set`), each once a playthrough | Done: `startBeginning`, `give` (`game/mods/campaign-start/src/runtime.ts`); tested in the fake game with the game's age switch and travel stood in (`test/game.test.ts`: they are the real game's), and the mod alone over `test/fixture-game` |
| Only in the campaign: it runs only while it is the story played, so the original story keeps its opening | By the campaigns framework |

## In one of the game's maps

A campaign with no map of its own may begin in one of the game's: `"arrive": "KakarikoVillage:KakarikoVillage_Entrance"`. The
game's New Game then loads the map it always does (no map of the campaign's takes Kokiri Forest's place); once its
opening is over (the start's `skip`s, or the game's own) and the playthrough has been in play `waits.begin` seconds,
Link is made the start's `age`, then taken to the map by the game's own travel (`world.travel`, the map's start
position by name, as a door takes him; up to `waits.tries` tries), then given the start's `gives`, and
`:start.begun` is set. A start position the map does not have is the game's to resolve (it may leave Link at the map's
origin): take the name from the game's own map (its start positions' names: Kakariko Village has
`KakarikoVillage_Entrance` and `Kakariko_MountainTrailSide`, among others; `read.placements` lists a map's). The map is
named as the game names it, with its age (`KakarikoVillage_Adult`) or without (`KakarikoVillage`): without, the
start takes the place's map of Link's age once his `age` is made (the game's travel takes a map's full name, as
`world.destinations()` lists them). A map of no age (`InsideTheDekuTree`) is named as it is.

```json
{
  "format": "flame.start/2",
  "skip": ["Opening_Introduction", "Opening_LoadingKokiriForest"],
  "arrive": "KakarikoVillage:Kakariko_MountainTrailSide",
  "age": "adult",
  "gives": [{ "item": "Item_Bottle" }, { "rupees": 50 }]
}
```

A start with only `age` or `gives` (no `arrive`) leaves Link where the game began and does the rest once in play.

An event with no branch for a skip can leave the game waiting: skip only events a run has shown to end cleanly. The
opening's two are the ones Longshot's Skip opening skips.

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/start/skip-opening.json` | What Longshot's Skip opening skips on a new game: the opening's two events |

**Not yet:**

- Link's items taken away at the start (the game's own Kokiri Sword, a slot emptied): the Mod API takes items, not
  equipment.
- Skipping on the original story too: that is Longshot's Skip opening setting (F1), the player's.

## Versions

- **1** (2026-11-30): the first; `arrive` added the same day (optional: files without it read as before). `waits`
  added 2026-12-10 (optional: the waits that were the mod's constants, the same values where it is left out).
- **2** (2026-12-10): `arrive` in one of the game's own maps, `age`, `gives`. Optional: a version 1 file reads as it
  is.
