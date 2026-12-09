# Bones (`flame.bones/1`)

An enemy's moves on its own body: a Blender animation of bones named as the game's skeleton names them, played on the
game enemy's bones on top of its own animation (`actors.setPose`, mode add), from a move's start. It is the enemy's
`bones.json` (its `bones`), written by `game/mods/campaign-battles/tools/export_bones.py` from a Blender file, never by hand: an armature with a
`bones` custom property stands in for the game's skeleton (its bones named as `actors.pose` gives them in a game run:
`Arm_1_R`; names only, nothing of the game's model in it), each of its actions is a clip (its custom property `loop`),
and an action's pose markers are the clip's marks. Flame of Hope's Grave Stalfos's throw, the example here, is keyed
in that campaign's `data/enemies/grave-stalfos/grave-stalfos.blend` (its `make_moves.py`). A move plays one by its
`clip` ([enemy.md](enemy.md#moves)).

The exporter is the mod's (`tools/export_bones.py`), run on your own Blender file:
`blender -b <your file.blend> --python <the mod's folder>/tools/export_bones.py -- <the enemy's folder>` writes that
folder's `bones.json`.

```json
{
  "format": "flame.bones/1",
  "fps": 30,
  "clips": {
    "throw": { "loop": false, "length": 1.1, "bones": ["Arm_1_R", "Spine_2"], "frames": [[[0, 0, 0], [0, 0, 0]]], "marks": [{ "at": 0.6, "name": "release" }] }
  }
}
```

| Field | | What |
|---|---|---|
| `fps` | 1 to 120 | Frames a second of every clip |
| `clips` | by name | Each `loop`, `length` (seconds), `bones` (the bones it turns, at most 64), `frames` (each a turn for every bone, in `bones`' order), `marks` (`at` seconds, `name`) |

A **turn** is `[pitch, yaw, roll]`, degrees, from the game's own animation in the bone's own axes: the pose bone's Euler
XYZ in Blender. Which axis does what on a game skeleton is found by posing it in a game run (the Stalfos's upper arm:
pitch and yaw together raise it high, more yaw thrusts it forward). The runtime lerps the frames; past a clip's end
the bones are the game's alone again.

A bone the game's model lacks is left out by the game. A clip's marks time its enemy's moves and sounds
([enemy.md](enemy.md)): a move's `{ "wait": "release" }` step waits for the clip's `release` mark (the Grave Stalfos's
bone leaves its hand there), and its `cues` play a sound on a mark (`{ "sound": "throw", "mark": "release" }`). A bone
no key of a clip turns is left out of it by the exporter. A clip or a mark a move or a cue names that the file does not
have is refused when the data is read, with the names it has; so is a move that waits for the end of a looping clip.

**Not yet:** turns only (no moves of a bone, no scale); the stand-in armature is not the game's model, so a clip is
checked in a game run.

## Versions

- **1** (2026-12-04): the first.
