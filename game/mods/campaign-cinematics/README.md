# Mapmaking toolbox: Cinematics

A Mapmaking toolbox mod (`game/mods/campaign-cinematics`). It plays in-engine cutscenes made in Blender: the camera's
flight, props moving, fire and sparks, sounds, and the timeline's events. It is a library: the mod that plays a
cinematic imports its shared code and runs it with its own permissions. It knows no campaign. The player's hooks say
where the origin is in the game, what a flag or an item's look is, and which mesh an item has. So it can serve any
campaign, or become a mod of its own (the Campaign-making-tools repository).

The campaign's scenes submod plays one when a scene names it (`game/mods/campaign-scenes/docs/scene.md`: `cinematic` and `origin`).
Flame of Hope's Flame Altar kindled is the first (the example in this page: its item `ember-blade`, its flag
`AltarLit`): that campaign's `data/scenes/altar-kindled/make.py` builds its `scene.blend` and exports it.

**For another campaign.** Nothing here is Flame of Hope's but the examples. A cinematic is one file,
`cinematic.json`, beside the pictures and sounds it names, in the folder of whatever plays it (a scene's folder,
`data/scenes/<id>/`). Make it in Blender with the mod's exporter, run on your own file:
`blender -b <your file.blend> --python <the mod's folder>/tools/export_cinematic.py -- <the folder to write it in>`.
A prop is an item of your campaign (a tier's id), a `set` names a flag of yours, a `look` an item of yours; `play`
names a state of Link's body, the game's own. A fault in the file is said, with its place, by the mod that plays it
as the scene begins (its log: the scene does not play).

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

The mod is a library with an entry that does nothing: it reaches no other mod, reads no flag and no data by itself,
and starts alone with no fault. What a cinematic names of another system is asked of the mod that plays it, through
the player's hooks, so that mod says what it has:

| The playing mod has | A cinematic may | Without it |
|---|---|---|
| an NPCs mod behind its `npc` hook | play a state of one of the campaign's NPCs by its id | the NPC is not found: said in the log, its play skipped (a character of the game's own, by its actor's name, needs nothing) |
| a flags mod behind its `set` hook | set a flag at a marker (`set <name>`) | the hook decides (the scenes mod: [its README](../campaign-scenes/README.md)); with no flags mod nothing keeps the flag |
| an items mod behind its `mesh` and `look` hooks | show a tier's mesh as a prop, stage a tier's look on Link | a prop with no mesh is not drawn (said in the log), a look is not staged; what the playing mod refuses is its own to say |
| nothing more | fly the camera, draw its pictures, play its sounds, play a state of Link's body | - |

The scenes mod is the one that plays cinematics today, and the one mod that requires this one.

## Made in Blender

`tools/export_cinematic.py` samples the open Blender file at 30 frames a second, from the scene's first frame to its
last, then keeps of each track only the keys its moves need (a frame lying within 2 mm, or 0.002 of a degree or a
quaternion's part, of the line between the keys around it is left out; a thing standing still is one key). Everything is taken around the empty named **Origin**. The mod playing it puts the origin somewhere in the game
and turns it, so one cinematic plays at any place it fits: any altar, any torch.

| In the Blender file | Becomes |
|---|---|
| The scene's camera (its place, where it looks, its lens) | The camera's eye, the point it looks at and its vertical field of view, each frame |
| An object with a `prop` property (an item's tier id: `ember-blade-3`) | That tier's mesh drawn, moved, turned and sized each frame (scale 0 or hidden in renders: not drawn) |
| An object with an `fx` property (a `.png` of the cinematic's folder) | An emitter: `count` billboards of it within `spread` metres, each rising `rise` m/s for `life` s then born again; their size is its `size` property times its scale, each frame. With `bone` (one of Link's, by the API's name: `weapon`, what his hand holds) and `along` (`"0 0 0.5"`, metres in the bone's axes), they stand along that bone and follow him |
| The object with a `link` property | Where Link stands as it starts and which way he faces (its -y) |
| A timeline marker `sound strike.wav` (`at Rim`: heard at that object; `vol 0.8`) | A sound of its folder played |
| `set AltarLit` | A flag set (the playing mod says whose) |
| `play CutS3` / `play -` | Link's body playing a state of his graph, held (the game's own plays of it cancelled) until the next, or given back |
| `play Act_Hammer by smith` / `play - by smith` | An NPC's body, the same way: one of the campaign's by its id (the playing mod's `npc` hook), or a character of the game's own by its actor's name (`by Npc_Kakariko_Carpenter`: the nearest to the origin, within 60 m) |
| `look ember-blade hidden` / `shown` / `effects 2.8 over 0.6` | An item's look on Link staged: hidden while a prop stands for it, or its effects scaled (the blade's fire more ardent) |

The axes are glTF's: metres, +y up, the origin's front +z (Blender's -y).

## The file: `flame.cinematic/1`

Its reference, field by field: [docs/cinematic.md](docs/cinematic.md); its JSON Schema, for an editor:
`schemas/cinematic.schema.json`. In short:

```json
{
  "format": "flame.cinematic/1",
  "length": 15.0,
  "camera": [[t, ex, ey, ez, lx, ly, lz, fov], ...],
  "props": [{ "item": "ember-blade-3", "frames": [[t, x, y, z, qx, qy, qz, qw, scale], ...] }],
  "fx": [{ "image": "spark.png", "count": 20, "spread": 0.3, "rise": 1.8, "life": 0.45, "frames": [[t, x, y, z, size], ...] }],
  "link": { "at": [0, 0, 1.15], "face": -180 },
  "events": [{ "t": 4.867, "sound": "strike.wav", "at": [0, 1.7, 0.38], "volume": 1 }, { "t": 9.733, "set": "AltarLit" }]
}
```

Each track is a list of keys, each its time in seconds then its values: the first at 0, each later than the one
before, none past `length`. The player mixes the two keys around each game frame in a line, and holds the last after
it. Read by
`game/campaign-lib/src/cinematics/cinematic.ts` (`readCinematic`), played by `game/campaign-lib/src/cinematics/player.ts` (`playCinematic`).

## In the game

- The game stops a mod whose script runs over 5 ms in a frame (8 ms in its first run). So a cinematic is read when
  its scene begins, its keys checked in one tight loop (the altar's: 18 KB, read in under 1 ms), at most 2
  billboards are made in a frame, a picture's alpha is set only when it moves by an eighth, and Link's pose is read
  every third frame (each read costs 1 to 3 ms).
- A billboard's size is fixed once it is made (the API sizes a billboard as it is made), so a picture whose size moves
  is made again each time its track's size has changed by more than 12%. It flickers, and a rising one fades, by its
  alpha.
- The props are drawn as overlay models, lit from above, not by the game's lights.
- Link is put at his place with `actors.setPosition`; the game may turn him itself (`setRotation` refuses Link).
- A state of Link's body is one his graph has, as Longshot reads it: `CutS3` plays, `CutS1` does not
  (`game/mods/campaign-scenes/docs/scene.md`).
- Stopped before its end (a map loading, the game out of play), a cinematic's sounds stop with it; at its own end
  they ring out. Skipped, they stop and its events still to come are done at once.
- A sound is a `.wav` or `.ogg` the game's audio reads (Longshot's audio guide says which: a WAV of 8,000 to
  192,000 Hz); one it cannot read plays nothing, with no word from the player.
- A cinematic that cannot start (the camera not given, Link not there to be put) gives the camera back and says
  why; the mod playing it decides what then (the scenes mod does not start that scene again in the session).

## Tests

`test/cinematics.test.ts`: a cinematic's file read, the faults a file can have, and the game's event modelled
(`test/model/cinematic/sword-drawn.json`): the reader, with no game. The player is played by the scenes mod's tests
(`game/mods/campaign-scenes/test`): a cinematic to its end, skipped, stopped by a map load, its sounds loaded once.

## Not yet

- A game NPC playing in a cinematic (a scene's shots can: `npc`, `play`, `to`).
- A fade, the game's letterbox bars, words on screen.
