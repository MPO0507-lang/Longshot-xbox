# Minigame (`flame.minigame/2`)

A game Link plays for a prize: who runs it, what a round costs and how long it lasts, what it is made of, and what
each win gives. One kind so far, `dive`: things set out under water, every one to be picked up before the clock runs
out. A file of `way: "game"` is one of the **game's own** minigames instead, only its prizes changed
([below](#a-game-minigame-changed-in-place)).

The example is Flame of Hope's Ember Pool Dive (its host Nessa, the NPC `diver`; its first prize the Sun Pearl, the
item tier `pearl`): a campaign of your own writes its minigames in `data/minigames/<id>/minigame.json`, each one's
sounds beside it.

```json
{
  "format": "flame.minigame/2",
  "id": "ember-pool-dive",
  "name": "The Ember Pool Dive",
  "kind": "dive",
  "host": "diver",
  "fee": 10,
  "time": 45,
  "origin": "player",
  "targets": [
    { "actor": "Obj_OrnamentalRupee_Green_MiniGame", "at": [0, -4, 6] },
    { "actor": "Obj_OrnamentalRupee_Red_MiniGame", "at": [0, -12, 20] }
  ],
  "prizes": [{ "item": "pearl" }, { "rupees": 20 }]
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"flame.minigame/2"` | required | The structure and its version (a version 1 file reads as it is) |
| `way` | `"round"` or `"game"` | `"round"` | `round`: a minigame of the campaign's, played by this mod (the fields below); `game`: one of the game's own, its prizes changed in place ([below](#a-game-minigame-changed-in-place)) |
| `id` | id | required | The minigame's id |
| `name` | text | required | Its name |
| `kind` | `"dive"` | required | What is played (the one kind so far) |
| `host` | NPC id or game actor name | | Who runs it: an NPC of the campaign (the NPC system starts a round when Link talks to it; a character of the game's taken, its npc.json's `takes`, is one too) or the game's own actor by its name (`Npc_Zora_002`): found as the round starts in the map Link is in, by its file, the nearest to him. With a `throw`, a round whose game-actor host is not there is refused, its reason said (`its host <actor> (an actor of the game's) is not in this map near Link: nobody throws its targets out`) |
| `map` | map name | | The map it is played in |
| `fee` | 0 to 999 | 0 | Rupees a round costs, paid as it starts; given back when the game makes none of its targets |
| `time` | 5 to 600 | required | Seconds a round lasts, of play: the clock stands still while the game is paused (its pause menu, or a mod holding it), and it starts once every target is out |
| `origin` | `"map"` or `"player"` | `"map"` | What `targets[].at` is measured from: the map's origin (a campaign map named in `map`: its scene's origin, lifted and wherever its joined group lays it; else the game map's), or where Link stands as the round starts |
| `targets` | list of 1 to 16 | required | What is set out: each the game's actor by its name (`actor`) and where (`at`, `[x, y, z]`, the game's units, y up). At most 16 a round |
| `prizes` | list of 1 to 8 | required | What each win gives, in order: the first win the first, and so on; the last one for every win after. Each an `item` (a tier of the campaign's by its id, or the game's item by its name) with its `count` (1), and/or `rupees`. The wins are counted in the playthrough (`:wins.<id>`), so a prize is given once: the Ember Pool's first, the Sun Pearl, never twice. Given by the host's talk when its dialog tells that prize (a `when.won` trigger: the host speaks to Link at once and gives it in the game's item-get after its lines, [dialog](../../campaign-dialogs/docs/dialog.md)); else put in the pouch and the purse at the win |
| `requires` | list of flags | none | Flags that must be set for it to be played |
| `music` | path | none | The song point: the round's music, a file of the minigame's folder (`.ogg` or `.wav`): it plays in the map's music's place from the clock's start (after a `throw`, once the targets are down) to the round's end, won, lost or stopped, as the game's own timed minigames play theirs; the map's ambient goes on under it, and the map's music comes back after. The maps submod plays it (its export `music`) |
| `win` | path | none | The sound of a win, a file of the minigame's folder: played once as the round is won |
| `lose` | path | none | The sound of a loss, a file of the minigame's folder: played once as the round is lost (time out, Link gone, stopped) |
| `throw` | object | none | The host throws the targets out as a round starts (it needs a `host`): the camera from `eye` on `look` (both measured as the targets are) and Link held still meanwhile, the host playing `play` (a state of its animation set), one target every `every` seconds (0.35) from its hands, each flown `flight` seconds (1) to its place, or to over it at the height `land` (a pool's water surface: the water stops it and it sinks onto its place). The clock starts once they are all down. Without one, the targets are set out at their places at once |

## A game minigame changed in place

A minigame of `way: "game"` is one the game already has (the diving game at the Zora's waterfall, an archery range),
where the game has it: the file changes **only its prizes**, while the campaign is played. Its host, talk, fee, rounds
and time stay the game's, and it is no round of this mod's (no debug-page Start, no wins counted).

```json
{
  "format": "flame.minigame/2",
  "id": "zora-diving-prize",
  "name": "The Zora diving game's prize",
  "way": "game",
  "host": "Npc_Zora_002",
  "map": "ZoraDomain_Child",
  "prizes": [{ "gives": "Item_Scale_Silver", "item": "Item_Scale_Gold" }]
}
```

| Field | Type | | What |
|---|---|---|---|
| `map` | a game map with its age (`ZoraDomain_Child`) | required | The map it is played in: its prizes change in that map alone (the game's name of it without the age) |
| `host` | game actor name | none | The game's host, for your own reading |
| `giver` | placement hash (`0x...`) | none | The host's placement: its prizes change when that host gives them alone. Leave it out when the game's event flow gives the prize (an event's gifts come from the game's system actor, which matches no giver) |
| `prizes` | list of 1 to 8 | required | Each `gives` (the item the game's event gives as the prize, by its name), given as `item` (a tier of the campaign's by its id, the items mod's, or the game's item by its name), and `count` (1 to 999: how many, in place of the event's own count; **Preview** in Longshot). One prize a `gives` |

A round's fields (`kind`, `fee`, `time`, `origin`, `targets`, `requires`, `throw`, `music`, `win`, `lose`) and a
prize's `rupees` are refused on a game minigame by name (give a rupee item instead).

What to know:

- Each prize is a **reward of the game's own** (Longshot's `rules.rewards`, by what an event gives: `where: { gives,
  map, giver }`), handed to the game as the mod starts: the item reaches the pouch where the game's event gives the
  prize, each time it does, while the event's text and the item its get box shows stay the game's. No code of the
  campaign's runs then. A tier of the campaign's is given as the item actor the items mod makes of it.
- **Several mods share the game's rewards**, a place one mod's: your pickups' chests and another mod's rewards may be
  there beside these. A prize another mod already has (the same `gives` in the same map from the same giver), or every
  prize while a randomizer holds the game's rewards alone (`items.rewards` in its manifest's `claims`), stays the
  game's, said in the log (`minigames: <id>: <gives> stays the game's prize: ...`, Longshot's reason naming the other
  mod). On a Longshot from before the shared claim (2026-12-10), rewards were one mod's at a time: with pickups
  rewarding chests, these prizes stay the game's that way.
- A build without `rules.rewards` keeps the game's prizes, said once.
- Two files of the campaign changing one prize (the same `gives`, map and giver) are refused by name.
- The mod holds `state.write` for it, as for a round's prize.

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked at the start (each prize's tier is the campaign's) | Done: `game/campaign-lib/src/minigames/catalog.ts` (the minigames submod's shared code: the campaign reads it too) |
| A round: fee paid, targets spawned (`actors.spawn`), each one the game removes counted (`actors.removed`; one removed while the others are still set out or thrown is counted as picked up), won when none is left in time, lost when the clock runs out or Link leaves the map; what is left taken away; the fee back when the game made no target | Done: `game/mods/campaign-minigames/src/dive.ts`; tested in the fake game (`game/mods/campaign-minigames/test`) |
| The prize of that win's count given, the wins kept with the playthrough (`:wins.<id>`) | Done |
| A prize its host tells: owed (`:prize.<id>`, that prize's number, kept with the playthrough until its talk gave it) and the host called on (the event `won`), when the dialogs submod has a talk for it (this submod's registry `tellers`: `{ minigame, prize }`, one each `when.won` trigger); else given at the win. One flag holds what is owed: a prize still owed when another told win comes is given at once, put in the pouch and the purse, before the new one takes its place | Done: `dive.ts` (`award`), `main.tsx`; tested in the fake game (`test/minigames.test.ts`: the pearl owed to Nessa; `test/fixture.test.ts`: no talk, given at once; the campaign's `test/quests.test.ts`: her talk asked for and the pearl given, then 20 rupees) |
| The HUD line while a round is on (picked up / total, seconds left; none picked up while the targets are set out or thrown) | Done: `game/mods/campaign-minigames/src/ui.tsx`; in English digits only (`0 / 5   45 s`) |
| The round's music (`music`) in the map's music's place while the clock runs, the map's back after | Done: `dive.ts` asks the maps submod (`music(file)`, `game/mods/campaign-maps/src/runtime.ts`); tested in the fake game (`game/mods/campaign-minigames/test`) |
| The win and lose sounds (`win`, `lose`) once at the round's end | Done: `dive.ts` (`end`), played by the minigames submod (`longshot/audio`); tested in the fake game |
| Started from the debug page | Done: the minigames submod's debug page, "Minigames" |
| Started by its host when Link talks to it | Done: a yes to the host's question (the campaign's talk) starts a round through the submod's export `startRound(id, host)`, the host's actor throwing the targets out (`throw`); tested in the fake game (`test/minigames.test.ts`) |
| A game minigame's prizes changed in place (`way: "game"`): each handed to the game as a reward of its own at the start; another mod's at the same place, or a randomizer's rewards, leave it the game's, said | Done: `game/mods/campaign-minigames/src/game.ts`, its reader `game/campaign-lib/src/minigames/game.ts` (the minigames mod's alone: the other mods read the rounds); tested in the fake game (`test/game.test.ts`, over `test/fixture-game`: the rewards made, the file's checks, a randomizer holding the rewards). **Not yet seen in the game**: Longshot's rewards by what an event gives are a preview (see below) |
| A host of the game's named by its actor (`host: "Npc_..."`) | Done: `startRound` finds it in the map by its file (`actors.list`), the nearest to Link, and it throws; not there with a `throw`, the round is refused and why is said; tested in the fake game (`test/runtime.test.ts`, `test/fixture-rounds`'s `game-toss`) |

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/minigame/zora-diving.json` (in the Flame of Hope repository's root, with the campaign's own tests) | The diving game at the top of the Zora's Domain waterfall: a fee, five rupees in the pool, a time limit, the Silver Scale for the first win |
| `game/mods/campaign-minigames/test/model/zora-diving-prize.json` (this mod's own tests: `test/game.test.ts`) | That diving game, the game's own, changed in place (`way: "game"`): its Silver Scale given as the Golden Scale |

**Not yet:**

- A target the game counts when Link touches it: here a target counts when the game removes it, for whatever reason
  (the Mod API also tells a removal when the game stops updating a far actor: whether it does so to a rupee across a
  wide pool is to be seen in a game run, as is whether it removes `Obj_OrnamentalRupee_*_MiniGame` when Link picks
  one up).
- A round is started wherever Link is: its `map` places its targets, it is not checked against the map he is in (a
  host's talk is in its map; the debug page's Start is not).
- A round's sounds (`music`, `win`, `lose`) are not checked to be there when the data is read: one that is missing is
  said in the mod's log as the round starts or ends.
- A win in the moment the playthrough's flags cannot be written (a few frames after a load) is not counted.
- The game's own minigame music and jingles by name: Longshot's `longshot/audio` plays a mod's files only. The sound
  points take the campaign's own files; Flame of Hope's three are stubs made by a script of its own repository
  (`tools/make_minigame_sounds.py`, not part of the mod), to be replaced by the real ones.
- Other kinds (a race, a target range, a timed fetch): each a new `kind` with its own fields.
- A game minigame's fee, time and rules (`way: "game"` changes its prizes only): each game's own flow, per game.
- A game minigame's prize by its event, seen in a run: Longshot's rewards by what an event gives are applied where the
  event's action gives the item; that a given minigame's prize goes through that action (and which `giver`, if any,
  it has) is for a run to show. A prize the game gives as rupees by a count (not an item) cannot be changed this way.
- A game minigame's prize changed under a flag (from a quest on): the rewards are handed to the game once, at the
  start.

## Versions

- **2** (2026-12-10): `way` (`"round"`, the default, or `"game"`: one of the game's own minigames, its prizes changed in
  place) and a game minigame's `giver` and prizes (`gives`, `item`, `count`). A version 1 file reads as it is.
- **1** (2026-11-30): the first. 2026-12-10: a `host` that is the game's actor is found in the map (it was taken for an NPC's id and never
  found: its throw was skipped with nothing said); no field changed.

## Adding a minigame's sounds

Put the files in the minigame's folder and name them in its `minigame.json`: `music` (a loop), `win` and `lose` (played
once). Each is optional, any `.ogg` or `.wav` of your own. (Flame of Hope's stubs are made by its repository's
`python3 tools/make_minigame_sounds.py`, the Ember Pool's: replace the file, keeping its name, or name another.)
