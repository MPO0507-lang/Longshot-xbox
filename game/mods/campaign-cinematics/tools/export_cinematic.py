"""A cinematic, exported from the open Blender file into flame.cinematic/2 (game/mods/campaign-cinematics/README.md): sampled at FPS
from the scene's first frame to its last, each track then thinned to the keys its moves need (`[t, ...values]`: what
lies on a line between two keys within TOL is left out), everything around the empty named "Origin" (its place and turn: where the
mod playing it puts the cinematic), in glTF's axes (metres, +y up, the origin's front +z).

- The scene's camera: its eye, a point 5 m ahead of it, and its vertical field of view, each frame.
- Each object with a "prop" custom property (a campaign item's id, `ember-blade-3`): its place, turn (a quaternion)
  and scale (0, or hidden in renders: not drawn), each frame.
- Each object with an "fx" custom property (a picture of the cinematic's folder, `spark.png`): an emitter, its place
  and the size of its pictures (its "size" property times its scale; 0 or hidden: none), each frame; its "count",
  "spread", "rise", "life" properties as the format has them, and "bone" (one of Link's, by the API's name) with
  "along" ("0 0 0.5": metres in the bone's axes) for pictures on Link's bone.
- The object with a "link" custom property: where Link stands as it starts, and which way he faces (its -y).
- The timeline's markers, each an event at its frame:
  `sound strike.wav` (heard as it is), `sound strike.wav at Brazier` (heard at that object), `... vol 0.8`;
  `set AltarLit` (a flag); `play CutS3` (Link's body playing a state, held), `play -` (given back);
  `play Act_Hammer by smith` (an NPC's body: the campaign's by its id, or the game's own by its actor's name, the
  nearest to the origin: `by Npc_Kakariko_Carpenter`), `play - by smith` (given back);
  `look ember-blade hidden`, `look ember-blade shown`, `look ember-blade effects 2.6 over 1.2` (an item's look).

Writes <the asset's folder>/cinematic.json. Run from a scene's make.py (export(folder)), or:
blender -b <file.blend> --python game/mods/campaign-cinematics/tools/export_cinematic.py -- <the asset's folder>
"""

import json
import math
import os
import sys

import bpy
from mathutils import Matrix, Vector

FPS = 30
# (how far a left-out frame may lie from the line between the keys kept around it: metres, degrees, a quaternion's part)
TOL = 0.002
# (Blender's axes to glTF's: x stays, z up becomes y, -y (the front) becomes +z)
C = Matrix(((1, 0, 0), (0, 0, 1), (0, -1, 0)))


def r(x, n=4):
    return round(float(x), n)


def local(origin, mw):
    """A world matrix as the origin's: (place, 3x3 turn) in glTF's axes."""
    m = origin.matrix_world.inverted() @ mw
    return C @ m.to_translation(), C @ m.to_3x3().normalized() @ C.transposed()


def thin(track):
    """The frames (each [t, ...values]) a line between keys gives back within TOL, kept as keys; the first and last always."""
    if len(track) <= 2:
        return track
    keep = [track[0]]
    k0 = 0
    for i in range(1, len(track) - 1):
        a, c = track[k0], track[i + 1]
        span = c[0] - a[0]
        fits = all(
            abs(track[m][d] - (a[d] + (c[d] - a[d]) * (track[m][0] - a[0]) / span)) <= TOL
            for m in range(k0 + 1, i + 1)
            for d in range(1, len(a))
        )
        if not fits:
            keep.append(track[i])
            k0 = i
    keep.append(track[-1])
    # (a track that stands still: one key)
    if len(keep) == 2 and all(abs(keep[0][d] - keep[1][d]) <= TOL for d in range(1, len(keep[0]))):
        return keep[:1]
    return keep


def visible(o):
    return not o.hide_render


def fov_v(cam):
    d = cam.data
    scn = bpy.context.scene
    aspect = scn.render.resolution_x / scn.render.resolution_y
    if d.sensor_fit == "VERTICAL":
        return math.degrees(d.angle_y)
    return math.degrees(2 * math.atan(math.tan(d.angle_x / 2) / aspect))


def export(asset_dir):
    scn = bpy.context.scene
    origin = scn.objects.get("Origin")
    if origin is None:
        raise SystemExit('export_cinematic: no empty named "Origin"')
    cam = scn.camera
    if cam is None:
        raise SystemExit("export_cinematic: the scene has no camera")
    start, end = scn.frame_start, scn.frame_end
    rate = scn.render.fps / scn.render.fps_base
    length = (end - start) / rate
    # (the samples from the first frame, FPS a second, none past the last frame: a scene whose rate FPS does not divide,
    #  24 frames a second, ends between two samples, and a key past its length is refused by the reader)
    count = int(math.floor(length * FPS + 1e-6)) + 1
    props = [o for o in scn.objects if "prop" in o]
    fxs = [o for o in scn.objects if "fx" in o]
    links = [o for o in scn.objects if "link" in o]
    out = {
        "format": "flame.cinematic/2",
        "x-what": scn.get("what", ""),
        "length": r(length, 3),
        "camera": [],
        "props": [{"item": o["prop"], "frames": []} for o in props],
        "fx": [],
        "events": [],
    }
    for o in fxs:
        e = {"image": o["fx"], "count": int(o.get("count", 1)), "spread": r(o.get("spread", 0)), "rise": r(o.get("rise", 0)), "life": r(o.get("life", 1))}
        if "bone" in o:
            e["bone"] = o["bone"]
            e["along"] = [r(float(x)) for x in str(o.get("along", "0 0 0.5")).split()]
        e["frames"] = []
        out["fx"].append(e)
    turned = [None] * len(props)
    for i in range(count):
        tt = r(i / FPS, 4)
        f = start + i / FPS * rate
        scn.frame_set(int(math.floor(f)), subframe=f - math.floor(f))
        eye, turn = local(origin, cam.matrix_world)
        # (the camera looks down its own -z: in glTF's axes, its turn applied to Blender's -z made glTF's)
        fwd = turn @ (C @ Vector((0, 0, -1)))
        ahead = eye + fwd * 5
        out["camera"].append([tt, r(eye.x), r(eye.y), r(eye.z), r(ahead.x), r(ahead.y), r(ahead.z), r(fov_v(cam), 2)])
        for k, o in enumerate(props):
            p, t = local(origin, o.matrix_world)
            q = t.to_quaternion()
            # (q and -q are one turn: kept on the side of the frame before, so the player's mix between two keys never
            #  goes through nothing as a prop turns past half a turn)
            if turned[k] is not None and q.dot(turned[k]) < 0:
                q.negate()
            turned[k] = q.copy()
            s = o.matrix_world.to_scale().x if visible(o) else 0
            out["props"][k]["frames"].append([tt, r(p.x), r(p.y), r(p.z), r(q.x, 5), r(q.y, 5), r(q.z, 5), r(q.w, 5), r(s)])
        for k, o in enumerate(fxs):
            p, _ = local(origin, o.matrix_world)
            s = float(o.get("size", 1)) * o.matrix_world.to_scale().x if visible(o) else 0
            out["fx"][k]["frames"].append([tt, r(p.x), r(p.y), r(p.z), r(max(0, s))])
    sampled = len(out["camera"])
    out["camera"] = thin(out["camera"])
    for t in out["props"] + out["fx"]:
        t["frames"] = thin(t["frames"])
    keys = len(out["camera"]) + sum(len(t["frames"]) for t in out["props"] + out["fx"])
    if links:
        scn.frame_set(start)
        p, t = local(origin, links[0].matrix_world)
        front = t @ Vector((0, 0, 1))
        out["link"] = {"at": [r(p.x), r(p.y), r(p.z)], "face": r(math.degrees(math.atan2(front.x, front.z)), 2)}
    for m in sorted(scn.timeline_markers, key=lambda m: m.frame):
        if m.frame < start or m.frame > end:
            raise SystemExit(f"export_cinematic: the marker {m.name!r} at frame {m.frame} is outside the scene's frames ({start} to {end})")
        tt = r(max(0, (m.frame - start) / rate), 3)
        w = m.name.split()
        if not w:
            continue
        if len(w) < 2:
            raise SystemExit(f"export_cinematic: the marker {m.name!r} at frame {m.frame} says no more than its kind")
        if w[0] == "sound":
            e = {"t": tt, "sound": w[1]}
            if "at" in w:
                o = scn.objects[w[w.index("at") + 1]]
                p, _ = local(origin, o.matrix_world)
                e["at"] = [r(p.x), r(p.y), r(p.z)]
            if "vol" in w:
                e["volume"] = float(w[w.index("vol") + 1])
        elif w[0] == "set":
            e = {"t": tt, "set": w[1]}
        elif w[0] == "play":
            e = {"t": tt, "play": None if w[1] == "-" else w[1]}
            if "by" in w:
                e["npc"] = w[w.index("by") + 1]
        elif w[0] == "look":
            e = {"t": tt, "look": w[1]}
            if "hidden" in w:
                e["hidden"] = True
            if "shown" in w:
                e["hidden"] = False
            if "effects" in w:
                e["effects"] = float(w[w.index("effects") + 1])
            if "over" in w:
                e["over"] = float(w[w.index("over") + 1])
        else:
            raise SystemExit(f"export_cinematic: the marker {m.name!r} at frame {m.frame} is not an event")
        out["events"].append(e)
    scn.frame_set(start)
    path = os.path.join(asset_dir, "cinematic.json")
    with open(path, "w") as f:
        f.write(json.dumps(out, separators=(",", ":"), ensure_ascii=False) + "\n")
    print(f"export_cinematic: wrote {path}: {length:.2f} s, {len(props)} props, {len(fxs)} emitters, {len(out['events'])} events, {keys} keys from {sampled} frames a track")


if __name__ == "__main__" and "--" in sys.argv:
    export(sys.argv[sys.argv.index("--") + 1])
