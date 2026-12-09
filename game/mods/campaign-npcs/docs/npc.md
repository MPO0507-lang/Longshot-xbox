# NPC (`flame.npc/2`)

A character of the campaign: its look (the game character whose body it has), its name, its day across the maps, and
what talking to it does. One folder an NPC: `data/npcs/<id>/npc.json`, its sounds beside it (and its words, the
dialogs mod's `dialog.json`).

The names in this page's examples (the smith, Bolder, the diver, Emberfall, the Ember Mine) are Flame of Hope's, the
campaign these mods were made for: in a campaign of your own they are your NPCs and maps. The looks, animations and
map names written `Like_This` are the game's own.

```json
{
  "format": "flame.npc/2",
  "id": "smith",
  "name": { "en": "Brann the Smith", "fr": "Brann le forgeron" },
  "look": "Npc_Hylia_031_Child",
  "age": "child",
  "day": [
    {
      "at": "6:00", "map": "KakarikoVillage", "go": [-12, 0, 18], "face": 90, "animation": "Act_Check_Stock",
      "sound": { "file": "anvil.wav", "every": [2.5, 5] }
    },
    { "at": "12:00", "map": "KakarikoVillage", "walk": [[-12, 0, 18], [-4, 0, 22], [2, 0, 14]], "closed": true },
    { "at": "21:00", "map": "HyruleField", "go": [30, 0, -40], "animation": "Act_Lookfar" }
  ],
  "talk": { "shop": "ember-forge" },
  "voice": "voice.wav"
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"flame.npc/2"` | required | The structure and its version |
| `id` | id, at most 20 | required | The NPC's id (shops' `keeper` and minigames' `host` name it) |
| `name` | text | required | Its name |
| `look` | game actor name | required | The game's character whose body it has: its model, animations and their sounds, skeleton, size and voice (`Npc_Hylia_031_Child`). Its behaviour and its talk are not that character's: every NPC is the game's plain `Npc_Hylia_001_Adult` with the look's body, and talks through its [dialog](../../campaign-dialogs/docs/dialog.md), so no character of the look's story comes with it. It must be a name of the player's game: `mod data` lists them (on your PC only) |
| `age` | `"child"` or `"adult"` | required | Which version of the maps it lives in |
| `day` | list of 1 to 16 actions | required | Its day, in the order of the hours: each holds from its hour until the next one's, the last through the night |
| `talk` | object | | What talking to it does after its words: `shop` (it sells that shop's offers in the same talk, the game's way: [shop](../../campaign-shops/docs/shop.md)) or `minigame` (starts a round). Its words are its [dialog](../../campaign-dialogs/docs/dialog.md)'s |
| `unseen` | `true` | | Its body hidden once it is spawned (`actors.setVisible`, the game's own model's shown flag): a presence Link talks to where something of the map stands, its name in the talk box (Flame of Hope's Flame Altar, its `data/npcs/the-altar`, before the altar's brazier). Its body is still there and still hit (stand it where Link does not walk); the game's Talk prompt shows on it as on any NPC |
| `moves` | `{ "walk"?, "run"? }`, each `{ "play", "speed" }` | | How it walks and runs between its places in a campaign map ([Moves](#moves)): `play` its look's own state (`Walk`, `Run`), `speed` in metres a second (0.2 to 12). Every visible NPC this mod moves has the move of each gait it goes by: a day that moves without it is refused when the data is read (`checkMoves`) |
| `voice` | `.wav` or `.ogg` of the campaign | | Its voice, played on it as each of its lines shows when its dialog's line has no sound of its own (a babble of the campaign's own, not the game's voices) |
| `reacts` | 1 to 8 reactions (below) | | How it reacts to an item Link **shows** near it (an [item](../../campaign-items/docs/item.md) with `slot: "own"`, chosen in the item selector and used with ZL or ZR), or to a [carriable](../../campaign-quests/docs/carriable.md) **brought** to it (put down by it while the quest step that needs it is next), as the game's characters react to a trade item shown them (Flame of Hope's smith seeing the Sun Pearl) |

### An action

| Field | Type | | What |
|---|---|---|---|
| `id` | id, at most 32 | | Its name, for a dialog's trigger to name it (`when.at`: what the NPC says there; `when.going`: what it says on its way there); once in the day |
| `at` | `"6:30"`, `"18:00"` or a whole hour | required (but in a day of one) | When it starts, by the game's clock |
| `map` | map name | required | Where: one of the game's maps by its name (`KakarikoVillage`), or one of the campaign's own by its id (`emberfall`: its `data/maps/<id>`, the maps mod's). A name that begins with a lower-case letter is the campaign's |
| `go` | `[x, y, z]` | one of `go`, `walk` | A place it goes to and stays at; `face` (degrees about y), `animation` and `sound` say how |
| `animation` | the look's own animation name | with `go`; it stands | What it does there (`Act_Check_Stock`): a name its look has, else it stands (said once in the log). Played once it is there: spawned at its place, or arrived from a walk; not held (the game's behaviour its own after it). Each look has its own: its body's animation state machine names them, and the game's schedules show which (`Act_Think_Wait`, `Act_LookAround`); the look `Npc_Hylia_031_Child` (Flame of Hope's smith) has `Act_GazeDown` and `Act_LookUp`, not `Act_Check_Stock` |
| `pose` | a state of the look's animation graph | with `go`, in a campaign map | What it holds there (`Ball_Wait`: a Goron curled up): played on its body, the game's own plays of its body cancelled for it (`actors.play`, `setAnimationRules`), played again whenever its body is found in another state. A state, not a schedule's animation: `actors.animation` reads the state a body plays (`Wait`); a name the look's graph has not is the log's warning. With a `pose`, the action's `animation` is not played: the pose holds its body |
| `rate` | 0 to 16 | with `pose`; 1 | The speed its pose plays at: 0 holds its first frame. Flame of Hope's smith mourning at his cold forge: `Crouch_Ed` (getting up from a crouch) held at 0, bent over with his hands on his face. Kept on its body (`actors.setAnimRate`) |
| `expression` | a face animation of the look | with `go`, in a campaign map | A face it holds there (`Face_Def_Sad_Blink`): played on its face slot, the game's own plays of its face cancelled for it. `actors.faceNames` lists a look's; its body's states are found by `actors.play` (ArgumentError for a name it lacks)
| `while` | a campaign flag's id, `!` before it for "while unset" | always | Only while that flag says so: an action the day passes over otherwise. Two actions may start at the same hour when their `while` tells them apart (the same flag, one with `!`): in Flame of Hope, Bolder pinned in the Goron Chamber `while: "!BoulderBlown"`, standing there freed `while: "BoulderBlown"`. A quest's progress is a flag too (`quest.<quest id>`, set once its first step is done: Flame of Hope's smith mourns `while: "!quest.the-last-fire"`, until Link first talks to him). The flags are the flags mod's. Read again every half second: as the flag changes, the NPC walks to its new place ([Moves](#moves)). In a campaign map only: in a map of the game's the game's schedule cannot say it yet ([Not yet](#not-yet)) |
| `sound` | `{ "file", "every": [least, most] }` | with `go` | Its work there, heard on it every `least` to `most` seconds (0.5 to 600) while it stands within 2.5 m of the place |
| `walk` | 2 to 64 points | one of `go`, `walk`, `path` | A path it walks (3 or more with `closed: true`, a circuit) |
| `path` | a path's name | one of `go`, `walk`, `path`; in a campaign map | A path drawn in the map (its empties `walk = "<path>/<k>"`, [map](../../campaign-maps/docs/map.md)) it walks round (closed) or there and back (Flame of Hope's diver round the pool, `pool-round`) |
| `by` | a path's name | with `go`, in a campaign map | A path drawn in the map it walks along on its way to this place, on at its end nearest to it |
| `gait` | `"walk"` or `"run"` | `"walk"` | How it gets there (most villagers have no run): in a game map given to the game's schedule; in a campaign map, the look's `moves` of that gait |
| `out` | `[x, y, z]` | in a campaign map | Where it leaves this map when its day's next action is in another: Link there, it walks (its `gait`) to `out`, then is gone (Flame of Hope's Bolder out of his chamber's doorway). Without it, it leaves by the map's exit or seam toward the other map ([Moves](#moves)) |

### A reaction

| Field | Type | | What |
|---|---|---|---|
| `to` | item, tier or carriable id | required | The item shown (`pearl`), or the carriable brought |
| `within` | 0.5 to 20 metres | 3 | How near Link it reacts (in the ground's plane) |
| `while` | a campaign flag's id, `!` before it for "while unset" | always | Only while that flag says so (`!SeenIt`: once) |
| `play` | a state of the look's body | | Played once (`Act_Ocarina_Applause`: clapping), the game's own plays of its body held off while it reacts |
| `expression` | a face animation of the look | | Played with it |
| `sound` | `.wav` or `.ogg` of its folder | | Played on it (`wonder.wav`) |
| `set` | a campaign flag, `:id` | | Set to 1 as it reacts: a quest step's `needs`, a dialog's `when` (a carriable brought sets its own `:brought.<id>` besides) |
| `for` | 0.2 to 20 seconds | 2.5 | How long it reacts before it goes back to what it did (its pose put back) |

It turns to Link as it reacts. One of `play`, `expression`, `sound` or `set` is needed.

A day may also hold one `{ "hide": "<seek>" }`: the NPC hides for that [seek](../../campaign-minigames/docs/seek.md), at the spot it picked for
it, until Link finds it (one action a spot of the seek, after the day's own; the day still needs its own place).

In one map a day walks at most one path, goes to at most 9 places and has at most 10 actions (what the game's
schedule of one character in one map holds); a day goes through at most 4 maps.

## Moves

In the game's own maps the game walks its characters between the places of their schedules (its pathfinding, their
looks' own walk and run). A campaign map has no schedule of the game's yet, so there the NPCs submod walks them the
same way (`game/mods/campaign-npcs/src/walks.ts`), with the look's `moves`:

- **Its day moves it on while Link is in the map**, by the hour or by a requirement (a `while` flag set or cleared: a
  quest's step done, an item given, Bolder freed by the boulder blown): the copy already there walks to its new place, at its gait's `speed`, its `play` state held on its body (the game's own plays of it cancelled while it
  walks), turned along its way; once there it faces its `face` and plays its action's `animation` or holds its `pose`.
- **A `walk` or `path` action**: it walks its path round (a closed one round and round, an open one there and back),
  from the waypoint nearest to where it is.
- **An NPC always walks**: never put at its next place nor made again there, whether
  the hour or a requirement moves it on. Every visible NPC the runtime moves (between two places of a campaign map, a
  round, or from one map to another) has its look's move for each gait it goes by, or the content refuses it
  (`checkMoves`, the package's `npcs/catalog.ts`). A look with no walk is given another look that has one.
- **Its next action is in another map**: it walks out by its way toward that map, then is gone: the action's `out`
  where it has one, else the map's exit (a loading zone, its box's foot) or seam (a joined map) toward the next map on
  the shortest way there over the maps' exits and seams (in Flame of Hope, a kid found in the mine goes home to the
  hideout out toward the town between them). An exit off the floor (a hole, its box down the shaft) is walked to as far
  as the navmesh goes: to the navmesh's point nearest it (the hole's rim), never put there. **Into a map**: when its day brings it in from
  another map while Link is there, it is spawned at the way it comes by, from the map before this one on that way (the
  arrival that map's exit to this one names, else the seam between them, else this map's arrival `From<OtherMap>`)
  and walks to its place, as the game's villagers come in at their doors. The maps submod hands the
  ways over with the maps laid (`ways` in `laid()`, the package's `maps/ways.ts`).
- **The way**: the game's own path over the map's navmesh (`nav.path`: the campaign's maps have one, made by the game
  of their solids as they load, [map](../../campaign-maps/docs/map.md#navmesh)); where it finds no whole way, the path drawn in
  the map (the action's `by`); else a straight line on one level. A round (`walk`, `path` round) is walked along its
  own points, straight between them.
  Between two levels with no way (a grotto under a town) it is put at its place.
- **A look without the move's state** (the game refuses it): it is put at its place, said once in the log. Known by
  look: another look with a state of the same name still walks.
- **A talk or a scene stops it** where it is (the game out of `play`); it goes on after. So does an item shown that it
  reacts to (`reacts`): it stands and reacts, then walks on.
- **Joined maps** (the maps mod's seams: several campaign maps laid side by side as one map of the game): an NPC has a
  copy for each map of its day, and its spots are each map's own metres wherever the map lies in the game. Its facing
  is turned as its map is. The debug page's Ground and Place here answer in the map's own metres too.
- What it says on its way: a dialog's `when.going` ([dialog](../../campaign-dialogs/docs/dialog.md)).

A move's `play` is a **state** of the look's animation graph, as `actors.play` takes it: `Walk` and `Run` (the
graphs' `Def_Move_Walk` and `Def_Move_Run` are clips inside them, refused by `play`). Read in the game (2026-12-05):
the Zora diver's look (`Npc_Zora_002`) has `Walk`, `Run` and `Swim_Walk`; `Npc_Hylia_035_Child` has no walk or run
state at all. Tried in the game on 2026-12-08, the Hylian child looks with `Walk`: 002, 003, 005, 009, 012, 030 to 034,
037, 040, 041, 045, 050 to 052, 054 to 057, 059, 060, 063 to 066, and the Running Man (with `Run`); `Walk` with both
`Act_GazeUp` and `Act_GazeDown`: 003, 050, 059; `Walk`, `Crouch_Ed`, `Act_GazeDown`, `Act_LookUp` and the face `Face_Def_Sad_Blink`: 031 to 034 (Flame of Hope's smith is 031).

## What the systems do with it

The NPCs are the NPCs submod's (`game/mods/campaign-npcs`, `system/campaign-npcs`): its content makes the copies, its entry
keeps them by the hour. A copy's id is `<GameId><k>` (`Smith0`: the k-th map of its day), its game name
`Npc_M<word of system/campaign-npcs>_<GameId><k>` (`Npc_Me5d59db1_Smith0`: the word is made of this mod's id,
so it changes with it), and another mod names it `system/campaign-npcs:Smith0` (`copyRef`: actors.list's `file`).
Its talk is the EventSetting row `<word of the dialogs mod>_Talk_<npc>` its dialog's talk is made as (`talkRow`): the
names in `game/campaign-lib/src/npcs/names.ts`. The dialogs, scenes and minigames find the copies in Link's map
with `presentNow` (`game/campaign-lib/src/npcs/present.ts`): in a campaign map and in a map of the game's alike.

| Part | Status |
|---|---|
| Read and checked at the start (its talk's shop or minigame exists: the campaign checks them, the submod has neither) | Done: `game/campaign-lib/src/npcs/catalog.ts` |
| A copy in each map of its day (`content.actor`: the plain character with the look's body, `add` of its ModelInfo, Animation, AS, BSA, ActorPositionCalculator, ELink, SLink, Physics, Voice, NpcMovementInfo, PathFinding, Perception and AttentionSender; its `talk` its dialog's), placed where its day starts there (`content.place`, static), with that map's part of the day as the game's own schedule (`content.path`, `content.schedule`): the game walks it | Done: `game/mods/campaign-npcs/src/declare.ts`; the declarations tested in the fake game |
| In one map at a time: its copy the game keeps by a schedule (in a map of the game's, or in a campaign map where its day is plain) is taken away in the map Link is in (`actors.despawn`) while its day has it in another map, at the map's load and as the hour moves on | Done: `game/mods/campaign-npcs/src/runtime.ts`; tested in the fake game (`test/runtime.test.ts`) |
| Its animation at a place: given to the game's schedule, played by the game | Done: `game/mods/campaign-npcs/src/declare.ts`; the declarations tested |
| Its pose at a place of a campaign map: held on its body (`game/mods/campaign-npcs/src/present.ts`) | Done; in the game (2026-12-03), Bolder curled up (`Ball_Wait`) under the boulder in the Goron Chamber |
| Its facing at a place of a campaign map: the spawn's rotation, and set again once the game lists it (`actors.setRotation`): the child Goron did not keep the spawn's | Done (`game/mods/campaign-npcs/src/present.ts`); tested; in the game (2026-12-03), Bolder freed faces the entrance |
| A part of its day by a flag (`while`): the day's actions that do not hold are passed over | Done: `game/campaign-lib/src/npcs/npc.ts` (`actionAt`, the runtime's flags); tested; in the game, Bolder pinned in the chamber until the boulder is blown |
| Its sounds: its look's own (its animations' steps and gestures, the game's); a place's work sound on its copy while it stands there; its voice when talked to | Done: `game/mods/campaign-npcs/src/sounds.ts` (the voice: `game/campaign-lib/src/npcs/voice.ts`, the dialogs' debug Talk); any `.wav` or `.ogg` of the NPC's folder (Flame of Hope's are synthesised by its own `tools/make_npc_sounds.py`); tested in the fake game |
| Talking to it: what it says (its [dialog](../../campaign-dialogs/docs/dialog.md)), then its shop's sale in the same talk, or a round of its minigame | The game's own talk (Talk prompt, A, the message box): `game/mods/campaign-dialogs`; also from the campaign's debug page, its Talks tab (Talk); where each stands against the ground: the NPCs submod's own debug page (Ground, Place here) |
| Walking between its places in a campaign map, as the hour or a requirement moves it (`moves`, a `walk` or `path` round, `by`, `out`): the game's path over the map's navmesh (`nav.path`), the path drawn in the map where it finds no whole way, else a straight line on one level | Done: `game/mods/campaign-npcs/src/walks.ts`, `src/present.ts`; tested in the fake game (the diver round the pool and back to it at 6:00, a way over the fake navmesh and without one, a talk stopping her, a look without the state; Bolder freed by the boulder blown running to his place: the campaign's test/talks.test.ts); the drawn paths read by the maps submod (game/mods/campaign-maps/test) |
| Reacting to an item shown (`reacts`): the items submod's event `shown` heard, the NPCs of Link's map near him that react to it turned to him, their body and face played, a sound, a flag set | Done: `game/mods/campaign-npcs/src/react.ts` (the shown item: `game/mods/campaign-items/src/show.ts`); tested in the fake game |

## Modelled from the game

| Model | What it says |
|---|---|
| `game/mods/campaign-npcs/test/model/npc/carpenter-boss.json` | The carpenters' boss (`Npc_Hylia_012_Child`) in Kakariko as a child: at the building site by day, home at night |
| `game/mods/campaign-npcs/test/model/npc/kakariko-villager.json` | A Kakariko villager in the square by day, walking home at night with its look's own walk (`Walk`) |
| `game/mods/campaign-npcs/test/model/npc/zora-diver.json` | A Zora (`Npc_Zora_002`) diving by day with its own animation (`Act_Dive`), looking up at night |

## Not yet

- **Arriving while Link is there**, for a copy the game keeps by a schedule (in a map of the game's, or a plain day
  in a campaign map): a copy taken away comes back when its map loads again, not when its hour comes while Link is in
  the map. (One this mod spawns in a campaign map walks in: `moves`.)
- **A walker the game puts to sleep.** In the game (2026-12-06) the diver walking her round was taken out of the
  actors' list (`removed`: the game's sleep of a far character) some 8 m from Link, nearer than a standing copy's 15
  to 20 m (perhaps measured from where it was spawned). Made again, it starts its round over from its first point. To
  look at: keeping the walker's place when it sleeps, and why the game sleeps it so near.
- **A `while`, or a hider's spots, in a map of the game's**: there the day is given whole to the game's schedule,
  which cannot say a flag yet: every action of that map is scheduled, held or not. Use them in the campaign's own maps.
- **An animation name is not checked** when the data is read: the Mod API cannot list a look's animations, so a
  wrong name shows only in a game run (it stands). Longshot could check it in `mod check` from the player's game.
- An animation while it walks (an upper-body one: the game's `MovingUpperAS`), or a different one when Link comes
  near or talks (the game's `ResponseWaitAS`, `ArrivalAS`): the content schedule does not take them yet.
- More than 16 poses, faces and walks held at once (`actors.setAnimationRules` keeps 16 rules a mod): the NPCs past
  them are the game's to play over, said once in the log.

## In a campaign of your own

- **What it needs beside it**: the flags mod (an action's or a reaction's `while`, a reaction's `set`), the maps mod
  (a campaign map of your own: where it lies, its drawn paths, its exits and seams), the items, pickups and shops mods
  (the maps' reader reads them) and the minigames mod (a `hide` in one of its seeks), as its `mod.toml` names them. An
  NPC's words need the dialogs mod (`dialog.json`), its `talk.shop` the shops mod, its `talk.minigame` the minigames
  mod: without them the NPC stands and walks, and says nothing.
- **Looks, animations, states and faces** are names of the player's own game: none is listed here but as an example.
  `Longshot.exe mod data --lists actors` lists the looks on your PC ([tutorial](tutorial.md)).
- **Spots** are set in the game, not typed: the debug page's Place here writes the data's line where Link stands.
- **Ids**: an NPC's id names its folder, its copies and its talk's row in the game, at most 20 characters, lower case
  words with `-`. Changing it later renames them.
- A data file may name this page's schema for your editor: `"$schema": "<path to>/game/mods/campaign-npcs/schemas/npc.schema.json"`
  at its top. The reader is the reference; the schema says the same for the fields it can.

## Versions

- **1** (2026-11-30): the first. Added the same day (optional, so still 1): `voice`, and a place's `sound`.
- Added 2026-12-03 (optional, so still 2): an action's `while` and `pose`.
- Added 2026-12-05 (optional, so still 2): `unseen`; `moves` and an action's `out`.
- **2** (2026-12-01): `talk.says` is gone (the words are the NPC's [dialog](../../campaign-dialogs/docs/dialog.md)'s), and a `talk` names a shop or
  a minigame. Migration: a version-1 file reads with `talk.says` dropped (a talk that only said something is gone);
  write the words in the dialog.
