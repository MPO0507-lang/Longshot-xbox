"""A map's collision checked against what it draws, before a run: invisible blocks and things Link walks through.

    blender -b data/maps/<id>/map.blend --python game/mods/campaign-maps/tools/check_solids.py -- [--bodies] [--json out.json]

The map's solids are what the reader makes of the scene (game/campaign-lib/src/maps/map.ts): each `wall` box and
each mesh of the look that is not `solid = 0`, solid AS ITS BOUNDS (the mesh's own box, scaled, turned about the up
axis only). What Link sees is the look's meshes (and, with --bodies, the game actors' static bodies, from the player's
own game: bodies.py; never saved). A solid is checked column by column (every 0.25 m over it), each point 0.3 m apart up to 2.5 m over its
foot (Link's reach): a point not in nor at (0.15 m) anything drawn is collision with nothing drawn there.

Reported:
  invisible   a solid with columns of more than 0.3 m of nothing drawn (its area and the deepest), a wall included
              (a wall is invisible by design: listed when nothing drawn, no game body and no game actor is in it,
              which is right at a map's edge, a blocked way, and wrong in the middle of a path)
  tilted      a solid mesh turned about another axis than up: its box ignores that turn (a ramp, a leaning plank)
  open        a mesh of the look drawn, not solid (solid = 0), taller than 0.5 m and wider than 0.3 m: Link walks
              through it (right for leaves, a web, a light's glow; wrong for a wall, a rock, a fence)
  no body     (with --bodies) a game actor placed that has no static body: it makes its own in the game, or none

Coordinates are the scene's (Blender: z up) and the game's (x, z up as y, -y as z) of the map, before its place."""

import json
import math
import sys

import bpy
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

sys.path.insert(0, __import__("os").path.dirname(__file__))
import export_map  # noqa: E402

STEP = 0.25
GAP = 0.3


def _args():
    a = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out = a[a.index("--json") + 1] if "--json" in a else None
    return "--bodies" in a, out


def _bvh(objects):
    """One tree of every object's evaluated triangles, in the world."""
    deps = bpy.context.evaluated_depsgraph_get()
    verts, polys = [], []
    for ob in objects:
        ev = ob.evaluated_get(deps)
        try:
            me = ev.to_mesh()
        except RuntimeError:
            continue
        m = ob.matrix_world
        base = len(verts)
        verts.extend(m @ v.co for v in me.vertices)
        polys.extend([base + i for i in p.vertices] for p in me.polygons)
        ev.to_mesh_clear()
    return BVHTree.FromPolygons(verts, polys) if polys else None


def _box(ob):
    """The solid the reader makes of `ob`: its centre, half sizes, turn about up (radians): map.ts boxOf."""
    lo = Vector([min(c[k] for c in ob.bound_box) for k in range(3)])
    hi = Vector([max(c[k] for c in ob.bound_box) for k in range(3)])
    loc, rot, sc = ob.matrix_world.decompose()
    turn = rot.to_euler("XYZ").z
    half = Vector([abs((hi[k] - lo[k]) * sc[k]) / 2 for k in range(3)])
    mid = Vector([(hi[k] + lo[k]) / 2 * sc[k] for k in range(3)])
    centre = loc + Matrix.Rotation(turn, 3, "Z") @ mid
    return centre, half, turn


def _tilt(ob):
    e = ob.matrix_world.to_euler("XYZ")
    return max(abs(math.degrees(e.x)), abs(math.degrees(e.y)))


def _parts(objects):
    """Each drawn object's own tree and world bounds: a point is inside one closed mesh by its own surfaces (meshes
    touching each other do not mix their faces)."""
    out = []
    for ob in objects:
        t = _bvh([ob])
        if t is None:
            continue
        ws = [ob.matrix_world @ Vector(c) for c in ob.bound_box]
        lo = Vector([min(v[k] for v in ws) - 0.2 for k in range(3)])
        hi = Vector([max(v[k] for v in ws) + 0.2 for k in range(3)])
        out.append((t, lo, hi, bool(ob.get("game_body"))))
    return out


def _seen(parts, p):
    """Whether `p` is in or at (0.15 m) something drawn: at one's surface, or inside one closed mesh (an odd number of
    its own surfaces above it). A game body is a shell, not closed: under it is in it."""
    up = Vector((0, 0, 1))
    for t, lo, hi, shell in parts:
        if not all(lo[k] <= p[k] <= hi[k] for k in range(3)):
            continue
        hit, _, _, dist = t.find_nearest(p)
        if hit is not None and dist <= 0.15:
            return True
        if shell:
            if t.ray_cast(p, up)[0] is not None:
                return True
            continue
        at, n = p.copy(), 0
        for _ in range(16):
            h = t.ray_cast(at, up)[0]
            if h is None:
                break
            n += 1
            at = h + up * 0.002
        if n % 2 == 1:
            return True
    return False


def _game(p):
    return [round(p.x, 2), round(p.z, 2), round(-p.y, 2)]


def check(scene, bodies=False):
    if bodies:
        import bodies as game_bodies

        counts = game_bodies.show(scene)
    else:
        counts = {}
    # (a scatter's emitter is neither drawn nor solid: map_kit.scatter)
    looks = [ob for ob in export_map._meshes(scene) if "room" not in ob.keys() and not ob.get("scatter")]
    drawn = looks + ([ob for ob in scene.objects if ob.get("game_body")] if bodies else [])
    tree = _parts(drawn)
    walls = [ob for ob in scene.objects if ob.get("wall") == 1]
    solids = [ob for ob in looks if ob.get("solid") != 0] + walls
    actors = [ob for ob in scene.objects if "actor" in ob.keys() and not ob.get("game_body")]
    report = {"invisible": [], "tilted": [], "open": [], "no body": []}
    for ob in solids:
        centre, half, turn = _box(ob)
        rot = Matrix.Rotation(turn, 3, "Z")
        top, bottom = centre.z + half.z, centre.z - half.z
        cells, deep, worst = 0, 0.0, None
        nx, ny = max(1, round(2 * half.x / STEP)), max(1, round(2 * half.y / STEP))
        # (heights Link reaches: from the box's foot up to 2.5 m over it)
        zs = [bottom + 0.15 + k * 0.3 for k in range(int((min(top, bottom + 2.5) - bottom - 0.15) / 0.3) + 1)]
        for i in range(nx):
            for j in range(ny):
                local = Vector(((i + 0.5) / nx * 2 * half.x - half.x, (j + 0.5) / ny * 2 * half.y - half.y, 0))
                p = centre + rot @ local
                run = best = 0.0
                for z in zs:
                    run = 0.0 if _seen(tree, Vector((p.x, p.y, z))) else run + 0.3
                    best = max(best, run)
                if best >= GAP:
                    cells += 1
                    if best > deep:
                        deep, worst = best, Vector((p.x, p.y, bottom + 0.15))
        area = cells * (2 * half.x / nx) * (2 * half.y / ny)
        if cells and area >= 0.1:
            kind = "wall" if ob.get("wall") == 1 else "mesh"
            near = []
            if kind == "wall":
                for a in actors:
                    d = rot.transposed() @ (a.matrix_world.translation - centre)
                    if abs(d.x) <= half.x + 1 and abs(d.y) <= half.y + 1:
                        near.append(f"{a.name} ({a['actor']})")
            report["invisible"].append({
                "name": ob.name, "kind": kind, "area": round(area, 2), "tallest": round(deep, 2),
                "of": round(4 * half.x * half.y, 2), "at": _game(worst), "actors": near,
            })
        if ob.type == "MESH" and ob.get("wall") != 1 and _tilt(ob) > 2:
            report["tilted"].append({"name": ob.name, "tilt": round(_tilt(ob), 1), "at": _game(centre)})
    # (what holds Link: the solids as boxes, and the game's bodies)
    boxes = [_box(ob) for ob in solids]
    held_by_body = _bvh([ob for ob in scene.objects if ob.get("game_body")]) if bodies else None

    def held(p):
        for centre, half, turn in boxes:
            d = Matrix.Rotation(-turn, 3, "Z") @ (p - centre)
            if abs(d.x) <= half.x + 0.05 and abs(d.y) <= half.y + 0.05 and abs(d.z) <= half.z + 0.05:
                return True
        return bool(held_by_body and held_by_body.find_nearest(p, 0.15)[0] is not None)

    for ob in looks:
        if ob.get("solid") != 0:
            continue
        own = _bvh([ob])
        if own is None:
            continue
        ws = [ob.matrix_world @ Vector(c) for c in ob.bound_box]
        lo = Vector([min(v[k] for v in ws) for k in range(3)])
        hi = Vector([max(v[k] for v in ws) for k in range(3)])
        nx, ny = max(1, round((hi.x - lo.x) / STEP)), max(1, round((hi.y - lo.y) / STEP))
        cells, worst = 0, None
        for i in range(nx):
            for j in range(ny):
                x, y = lo.x + (i + 0.5) * (hi.x - lo.x) / nx, lo.y + (j + 0.5) * (hi.y - lo.y) / ny
                top = own.ray_cast(Vector((x, y, hi.z + 0.01)), Vector((0, 0, -1)), hi.z - lo.z + 0.02)[0]
                if top is None:
                    continue
                low = own.ray_cast(Vector((x, y, lo.z - 0.01)), Vector((0, 0, 1)), hi.z - lo.z + 0.02)[0]
                # (a thing Link would bump: half a metre of it at least, its middle and foot not held)
                if low is None or top.z - low.z < 0.5:
                    continue
                if not held(Vector((x, y, (top.z + low.z) / 2))) and not held(Vector((x, y, low.z + 0.3))):
                    cells += 1
                    worst = worst or Vector((x, y, (top.z + low.z) / 2))
        area = cells * (hi.x - lo.x) / nx * (hi.y - lo.y) / ny
        if area >= 0.1:
            report["open"].append({"name": ob.name, "area": round(area, 2), "at": _game(worst)})
    report["open"].sort(key=lambda r: -r["area"])
    report["no body"] = sorted(a for a, n in counts.items() if n == 0)
    report["invisible"].sort(key=lambda r: -r["area"])
    return report


def main():
    bodies, out = _args()
    r = check(bpy.context.scene, bodies)
    for k in ("invisible", "tilted", "open"):
        print(f"== {k}: {len(r[k])}")
        for x in r[k]:
            print("  " + json.dumps(x))
    print(f"== no body: {', '.join(r['no body']) or 'none'}")
    if out:
        with open(out, "w") as f:
            json.dump(r, f, indent=1)


if __name__ == "__main__" and bpy.app.background:
    main()
