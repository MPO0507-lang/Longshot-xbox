# Rig (`flame.rig/1`)

An enemy's mesh as parts, each its own glTF turning about its joint, and its clips: every part's place and turn,
sampled. It is the enemy's `rig.json`, beside its `parts/` (each part's path written from the enemy's folder), written by
`game/campaign-lib/tools/export_rig.py` from a Blender file, never by hand: an object with a `part` custom
property is a part (its origin its joint, maybe parented to another part), an action named `<clip>.<part>` is that
part's keys in that clip (its custom property `loop`), and an action's pose markers are the clip's marks. The battles
system plays it (`game/campaign-lib/src/rigs/animate.ts`, shared by the items and the battles, [enemy.md](../../mods/campaign-battles/docs/enemy.md#its-rigs-clips)).

```json
{
  "format": "flame.rig/1",
  "fps": 15,
  "parts": [{ "name": "arm-l", "file": "parts/arm-l.glb", "rest": [0.98, 1.78, 0, 0, 0, 0, 1] }],
  "clips": {
    "walk": { "loop": true, "length": 1.0, "frames": [[[0.98, 1.78, 0, 0.17, 0, 0, 0.98]]], "marks": [{ "at": 0.233, "name": "step" }] }
  }
}
```

| Field | | What |
|---|---|---|
| `fps` | 1 to 60 | Frames a second of every clip |
| `parts` | 1 to 16 | `name` (lower case words with `-`), `file` (its `.glb`, its origin at its joint), `rest` (its pose at rest) |
| `clips` | by name | Each `loop`, `length` (seconds), `frames` (each a pose for every part, in `parts`' order), `marks` (`at` seconds, `name`: the enemy's sound of that name played there). `idle` is required |

A **pose** is `[x, y, z, qx, qy, qz, qw]`: the part's origin from the rig's origin (metres; glTF's axes: +y up, front
+z) and its turn, a unit quaternion. The runtime blends frames (positions lerped, turns slerped), scales and turns the
pose by the enemy's `mesh`, then gives each part the game's yaw, pitch and roll (`R = Ry(yaw) Rx(-pitch) Rz(roll)`).
Quaternions rather than angles: a fist raised overhead passes pitch's ±90, where angles jump.

**Not yet:** rigid parts only (no skinning, no bending): what `gfx.world.model` draws. A rig is an asset, not one of the
game's events: it has no game event to model; Flame of Hope's golem's own rig is its test (the campaign's `test/enemies.test.ts`; the reader's and the player's rules in `test/lib.test.ts`).

## Versions

- **1** (2026-11-30): the first.
