"""A rig of the campaign, exported from the open Blender file: each object with a "part" custom property is a part
(its origin its pivot, maybe parented to another part), and each action named "<clip>.<part>" is that part's keys in
that clip (the action's custom property "loop", true for a looping clip; its pose markers the clip's marks, a sound
of the enemy's played there). Writes each part's mesh as its own glTF (its
origin at its pivot, in its rest pose) and the rig, flame.rig/1 (game/campaign-lib/docs/rig.md): every part's place and turn from
the rig's origin, sampled at FPS, in glTF's axes (metres, +y up, front +z): [x, y, z, qx, qy, qz, qw], the turn a unit
quaternion (blended by the runtime, then made the game's yaw, pitch and roll).

Writes into the enemy's own folder (data/enemies/<id>/): parts/<part>.glb and rig.json, the rig's paths relative to it.
Run from an enemy's make.py, or: blender -b <file.blend> --python game/campaign-lib/tools/export_rig.py -- <the enemy's folder>
"""

import json
import os
import sys

import bpy
from mathutils import Matrix

FPS = 15
# (Blender's axes to glTF's: x stays, z up becomes y, -y (the front) becomes +z)
C = Matrix(((1, 0, 0), (0, 0, 1), (0, -1, 0)))


def pose(o):
    mw = o.matrix_world
    p = C @ mw.to_translation()
    q = (C @ mw.to_3x3().normalized() @ C.transposed()).to_quaternion()
    return [round(p.x, 4), round(p.y, 4), round(p.z, 4), round(q.x, 5), round(q.y, 5), round(q.z, 5), round(q.w, 5)]


def export(asset_dir):
    scene = bpy.context.scene
    parts = sorted((o for o in scene.objects if "part" in o), key=lambda o: o["part"])
    if not parts:
        sys.exit('export_rig: no object of this scene has a "part" custom property: nothing to export')
    for o in parts:
        o.animation_data_create()
        o.animation_data.action = None
    scene.frame_set(1)
    os.makedirs(os.path.join(asset_dir, "parts"), exist_ok=True)
    rig = {"format": "flame.rig/1", "fps": FPS, "parts": [], "clips": {}}
    # each part's mesh, at its own origin
    for o in parts:
        keep = o.matrix_world.copy()
        o.matrix_world = Matrix.Identity(4)
        bpy.context.view_layer.update()
        bpy.ops.object.select_all(action="DESELECT")
        o.select_set(True)
        file = f"parts/{o['part']}.glb"
        bpy.ops.export_scene.gltf(filepath=os.path.join(asset_dir, file), export_format="GLB", export_yup=True, use_selection=True,
                                  export_apply=True, export_materials="EXPORT", export_animations=False)
        o.matrix_world = keep
        bpy.context.view_layer.update()
    for o in parts:
        rig["parts"].append({"name": o["part"], "file": f"parts/{o['part']}.glb", "rest": pose(o)})
    # each clip, sampled
    clips = sorted({a.name.split(".", 1)[0] for a in bpy.data.actions if "." in a.name})
    for clip in clips:
        acts = {o["part"]: bpy.data.actions.get(f"{clip}.{o['part']}") for o in parts}
        if not any(acts.values()):
            sys.exit(f'export_rig: the clip "{clip}" has no action "{clip}.<part>" for a part of this scene '
                     f'(parts: {", ".join(o["part"] for o in parts)})')
        end = max(int(a.frame_range[1]) for a in acts.values() if a)
        for o in parts:
            a = acts[o["part"]]
            o.animation_data.action = a
            if a is not None and len(a.slots) and o.animation_data.action_slot is None:
                o.animation_data.action_slot = a.slots[0]
        step = bpy.context.scene.render.fps / FPS
        frames, f = [], 1.0
        while f <= end + 1e-6:
            scene.frame_set(int(f), subframe=f - int(f))
            frames.append([pose(o) for o in parts])
            f += step
        loop = any(bool(a.get("loop", False)) for a in acts.values() if a)
        fps = bpy.context.scene.render.fps
        marks = sorted({(round((m.frame - 1) / fps, 3), m.name) for a in acts.values() if a for m in a.pose_markers})
        rig["clips"][clip] = {"loop": loop, "length": round((end - 1) / fps, 3), "frames": frames,
                              "marks": [{"at": w, "name": n} for w, n in marks]}
        for o in parts:
            o.animation_data.action = None
    scene.frame_set(1)
    path = os.path.join(asset_dir, "rig.json")
    with open(path, "w") as fh:
        json.dump(rig, fh, separators=(",", ":"))
        fh.write("\n")
    print("wrote", os.path.normpath(path), "with", len(parts), "parts,", ", ".join(f"{c} ({len(rig['clips'][c]['frames'])})" for c in clips))


if __name__ == "__main__" and "--" in sys.argv:
    export(sys.argv[sys.argv.index("--") + 1])
