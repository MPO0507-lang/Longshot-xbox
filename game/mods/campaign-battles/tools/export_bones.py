"""Bone clips of the campaign, exported from the open Blender file: an armature with a "bones" custom property stands
in for a game enemy's skeleton (its bones named as the game names them, as `actors.pose` gives them: names only, no
model of the game's), and each of its actions is a clip, played on the game enemy's own bones on top of its own
animation (`actors.setPose`, mode add). Every bone a clip turns is written, sampled at FPS: its turn from rest in its
own axes, in degrees, as [pitch, yaw, roll] = the pose bone's Euler XYZ (the game's axes of that bone, found by
posing it in a game run). An action's custom property "loop" makes it loop; its pose markers are the clip's marks
(`release`: when a thrown thing leaves the hand).

Writes the asset's bones.json, flame.bones/1 (game/mods/campaign-battles/docs/bones.md).
Run from an enemy's make script, or: blender -b <file.blend> --python game/mods/campaign-battles/tools/export_bones.py -- <the enemy's folder>
"""

import json
import math
import os
import sys

import bpy

FPS = 30


def fcurves(act):
    """An action's F-curves: Blender 5's layered actions keep them in each strip's channel bags."""
    if hasattr(act, "fcurves"):
        return list(act.fcurves)
    return [fc for layer in act.layers for strip in layer.strips for bag in strip.channelbags for fc in bag.fcurves]


def export(asset_dir):
    scene = bpy.context.scene
    arm = next(o for o in scene.objects if o.type == "ARMATURE" and "bones" in o)
    arm.animation_data_create()
    out = {"format": "flame.bones/1", "fps": FPS, "clips": {}}
    for act in sorted(bpy.data.actions, key=lambda a: a.name):
        arm.animation_data.action = act
        first, last = (int(round(f)) for f in act.frame_range)
        names = sorted({fc.data_path.split('"')[1] for fc in fcurves(act) if fc.data_path.startswith("pose.bones")})
        frames = []
        moved = set()
        n = round((last - first) / scene.render.fps * FPS)
        for k in range(n + 1):
            scene.frame_set(first, subframe=0.0)
            t = first + k * scene.render.fps / FPS
            scene.frame_set(int(t), subframe=t - int(t))
            row = []
            for b in names:
                e = arm.pose.bones[b].rotation_euler
                turn = [round(math.degrees(e.x), 2), round(math.degrees(e.y), 2), round(math.degrees(e.z), 2)]
                if any(turn):
                    moved.add(b)
                row.append(turn)
            frames.append(row)
        # (a bone the clip never turns is left out)
        keep = [i for i, b in enumerate(names) if b in moved]
        frames = [[row[i] for i in keep] for row in frames]
        names = [names[i] for i in keep]
        marks = [{"at": round((m.frame - first) / scene.render.fps, 3), "name": m.name} for m in sorted(act.pose_markers, key=lambda m: m.frame)]
        out["clips"][act.name] = {"loop": bool(act.get("loop", False)), "length": round((last - first) / scene.render.fps, 3), "bones": names, "frames": frames, "marks": marks}
    arm.animation_data.action = None
    path = os.path.join(asset_dir, "bones.json")
    with open(path, "w") as f:
        json.dump(out, f, separators=(",", ":"))
        f.write("\n")
    print("wrote", os.path.normpath(path))


if __name__ == "__main__" and "--" in sys.argv:
    export(sys.argv[sys.argv.index("--") + 1])
