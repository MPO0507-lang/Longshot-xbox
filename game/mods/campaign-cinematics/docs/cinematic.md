# Cinematic (`flame.cinematic/2`)

An in-engine cutscene made in Blender: the camera's flight, props moving, pictures of fire and sparks, sounds, and a
timeline of events. It is one file, `cinematic.json`, beside the pictures and sounds it names, written by the mod's
exporter (`tools/export_cinematic.py`: the README says what in the Blender file becomes what), not by hand. The mod
that plays it (the scenes mod: a scene's `cinematic`) says where its origin is in the game.

The example is Flame of Hope's Flame Altar kindled (its item `ember-blade`, its flag `AltarLit`); a campaign of your
own names its own items and flags.

```json
{
  "format": "flame.cinematic/2",
  "length": 15.0,
  "camera": [[0, 0.2, 2.4, -4.1, 0, 1.2, 0, 40], [15, 1.8, 1.6, -2.2, 0, 1.4, 0, 32]],
  "props": [{ "item": "ember-blade-3", "frames": [[0, 0, 1.7, 0.4, 0, 0, 0, 1, 0], [9.7, 0, 1.7, 0.4, 0, 0, 0, 1, 1]] }],
  "fx": [{ "image": "spark.png", "count": 20, "spread": 0.3, "rise": 1.8, "life": 0.45, "frames": [[0, 0, 1.7, 0.4, 0], [4.9, 0, 1.7, 0.4, 0.12]] }],
  "link": { "at": [0, 0, 1.15], "face": -180 },
  "events": [
    { "t": 2.7, "play": "ChargeWait" },
    { "t": 4.867, "sound": "strike.wav", "at": [0, 1.7, 0.38], "volume": 1 },
    { "t": 9.733, "set": "AltarLit" },
    { "t": 9.733, "look": "ember-blade", "hidden": true },
    { "t": 15, "play": null }
  ]
}
```

Everything is around the cinematic's **origin**, in glTF's axes: metres, +y up, the origin's front +z.

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"cinematic/2"`, a prefix before it or not | required | The structure and its version (a version 1 file reads the same). The exporter writes the toolbox's word, `"flame.cinematic/2"`; bare, or with your campaign's own prefix, reads the same ([the format's prefix](../../../campaign-lib/docs/data.md#the-formats-prefix)) |
| `length` | 0.1 to 120 | required | Seconds |
| `camera` | a track, 7 values a key | required | The camera's flight: its eye (x y z), the point it looks at (x y z, not the eye) and its vertical field of view (5 to 140 degrees) |
| `props` | at most 8 | none | Each an `item` (a tier of the campaign's items, by its id: its mesh is drawn) and its `frames`, a track of 8 values a key: its place (x y z), its turn (a unit quaternion, x y z w) and its scale (0: not drawn) |
| `fx` | at most 16 | none | The pictures standing in the world (below) |
| `link` | `{ at, face }` | none | Where Link stands as it starts (`at`, around the origin) and which way he faces (`face`, degrees about y from the origin's front, 0) |
| `events` | at most 64, in their time order | none | What the timeline does (below) |

A **track** is a list of 1 to 4096 keys, each its time in seconds then its values: the first at 0, each later than the
one before, none past `length`. The player mixes the two keys around each game frame in a line, and holds the last
after it. A field starting `x-` is a note, read by nothing; the file's top may name its JSON Schema (`$schema`).

### A picture's emitter (`fx`)

| Field | Type | | What |
|---|---|---|---|
| `image` | a `.png` of the cinematic's folder | required | The picture, drawn as billboards |
| `count` | 1 to 32 | 1 | How many of it |
| `spread` | 0 to 5 | 0 | Scattered within this many metres of the emitter |
| `rise`, `life` | 0 to 10 m/s, 0.1 to 10 s | 0, 1 | Each rises `rise` metres a second for `life` seconds, then is born again (0: standing); a rising one fades as it goes |
| `bone` | a bone's name | none | On a bone of Link's, by the Mod API's name (`weapon`: what his hand holds): the pictures follow him, and the keys' place is not read |
| `along` | `[x, y, z]` | `[0, 0, 0.5]` | With `bone`: spaced along this, metres in the bone's axes |
| `frames` | a track, 4 values a key | required | The emitter's place (x y z) and the size of its pictures (metres high; 0: none shown) |

### An event

Each has its time `t` (seconds, 0 to `length`) and one kind, with that kind's own fields only:

| Event | Its fields | What |
|---|---|---|
| `{ "t", "sound": "strike.wav" }` | `at` `[x, y, z]`, `volume` 0 to 2 (1) | A `.wav` or `.ogg` of the cinematic's folder played: heard at `at` (around the origin), or as it is |
| `{ "t", "set": "AltarLit" }` | | A flag set (the playing mod says whose: the scenes mod sets the campaign's) |
| `{ "t", "play": "CutS3" }` | `npc` | Link's body playing a state of his graph, held until the next (the game's own plays of it cancelled); `null` gives his body back. With `npc`, that NPC's body instead, the same way: one of the campaign's NPCs by its id (where the NPCs mod spawned it), or a character of the game's own by its actor's name (`"npc": "Npc_Kakariko_Carpenter"`: the nearest one to the origin, within 60 m, as the game placed it; every one of the game's NPCs is a candidate, not only one your campaign `takes`). `{ "t", "play": null, "npc": "..." }` gives that body back, asking it again for the state it played before the cinematic held it (its waiting, its work: read with `actors.animation` as it was first held); all are given back at the end. One not there is said in the log and its play skipped |
| `{ "t", "look": "ember-blade", "hidden": true }` | `hidden`, `effects` 0.2 to 5, `over` seconds (0) | An item's look on Link staged: hidden while a prop stands for it, or its effects scaled over `over` seconds; given back at the end |

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked (each fault with its file and its place) | Done: `game/campaign-lib/src/cinematics/cinematic.ts` (`readCinematic`); tested (`test/cinematics.test.ts`). The scenes mod reads each scene's cinematic as the mod starts, one a frame, and says a faulty one in its log |
| Played: the camera its own, the props and pictures drawn, the events done as their time comes; Link put at his place in its first frames | Done: `game/campaign-lib/src/cinematics/player.ts` (`playCinematic`), run in the mod that plays it with that mod's permissions; tested by the scenes mod (`game/mods/campaign-scenes/test`) |
| Skipped: ended at once as it would have (Link put, its flags, poses and looks done in their order, no camera, picture or sound) | Done; tested by the scenes mod |
| Stopped before its end: the camera given back, what it drew taken away, its sounds stopped | Done; tested by the scenes mod |
| An NPC's body (`play` with `npc`, version 2): the campaign's by the playing mod's `npc` hook, the game's own found by its actor's name nearest the origin (`actors.list`), held by the mod's animation rules with Link's, given back at its `null` and at the end, with the state it played before asked again | Done: `player.ts`; tested by the scenes mod (`game/mods/campaign-scenes/test/runtime.test.ts`, test/fixture-play's `forge`: the game's smith at the forge hammers, not the one 200 m off; the campaign's runner cheers; both held, then given back, each to the state it played before). In the game: a game NPC given back stood in its waiting state until talked to (12-10), before its state was asked again; the re-check is to come |
| Its sounds loaded once for every play (a mod may hold 64 sounds) | Done; tested by the scenes mod |

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/cinematic/sword-drawn.json` | The sword drawn from its pedestal: the camera down from above and round to Link's side, a light rising round the blade, a flag once it is drawn (written by hand, the numbers made up) |
| `test/model/cinematic/carpenters-cheer.json` | Kakariko's carpenters' boss watching, then cheering as the building is done: a character of the game's by its actor's name (made-up), held, then given back (version 2) |

**Not yet:**

- An NPC walked along a path in a cinematic (a scene's shots can: `to`); a cinematic plays an NPC's state where it
  stands.
- A fade, the game's letterbox bars, words on screen.
- Link's own animation of a cutscene: `play` names a state of his body's graph, as Longshot reads it, not a clip of
  the game's cutscenes.
- The files a cinematic names (its pictures, its sounds, its props' items) are not checked to be there when it is
  read: a missing one is said in the log as it plays.

## Versions

- **1** (2026-12-05): the first.
- **2** (2026-12-10): a `play`'s `npc` (the campaign's NPC, or a character of the game's own by its actor's name).
  Optional: a version 1 file reads as it is.
