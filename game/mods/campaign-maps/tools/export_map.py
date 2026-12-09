"""A map's Blender scene exported as the campaign's map file: glTF 2.0 binary (map.glb), from Blender's own glTF
exporter, with each object's custom properties kept (glTF `extras`): what src/maps reads (game/mods/campaign-maps/docs/map.md).

In Blender: File > Export > glTF 2.0 (.glb), Format "glTF Binary", Include > Custom Properties ON, Transform > +Y Up
ON, Data > Mesh > Apply Modifiers ON. Or, from a map's make script or Blender's Python console:

    import sys; sys.path.insert(0, "<Longshot>/game/mods/campaign-maps/tools"); from export_map import export; export("<campaign>/data/maps/<id>")

What an object is, by its custom properties (Object Properties > Custom Properties):
  actor = "Obj_Pot"            one of the game's actors placed there (by name only: no game mesh is ever in the file);
                               params = {...} (a dictionary) its placement's parameters
  start = "Gate"               an arrival point: Link arrives here, facing along the empty's arrow (tipped flat;
                               an upright empty: its front, Blender's -Y)
  pickup = "goron-bracelet"    an item of the game's lying there, taken as a piece of heart is (data/pickups)
  shelf = "goron-stall"        a shelf shop's keeper stands here, facing the counter (data/shops, way "shelf");
  shelf = "goron-stall/0"      and offer 0's goods sit here, on the shelf behind it
  exit  = "ember-mine:Path"    a loading zone (its box: the object's scale): Link goes to that map's arrival;
                               open = "WebBurnt" only once that campaign flag is set
  join  = "ember-mine"         the seam to a joined map: walking through it needs no loading screen
  wall  = 1                    an invisible wall or floor: a box, the object's bounds
  water = 1                    a box of water, not drawn (the framework places the game's water plane on its
                               top): Link swims in it, its top the surface
  turf  = "Default"            the game's field grass (Hyrule Field's turf) over the object's rectangle: a stand-in
                               (map_kit.turf_area), not drawn, not solid, exported as data only; the game lays
                               its blades on the solids under it ("Default", "Fresh", "FreshHalf")
  navmesh = 1                  (on a mesh) walkable ground of the map's navmesh where it has no solid (a slope its look
                               draws, a bridge): a stand-in (map_kit.nav_area), blue and see-through in Blender, not
                               drawn, not solid, exported as data only (its triangles, a node `nav` of map.glb); the
                               game makes the map's navmesh of its solids and these at the map's load
  navmesh = 0                  (on a wall or a mesh of the look) left out of the map's navmesh (a counter, the forge,
                               a pool's edge): still solid, the game's characters walk round it, not on it
  anything else on a mesh      the campaign's own look (its mesh and base colours), drawn in the map, solid as its
                               bounds; with solid = 0 it only draws (look.glb alone: map.glb leaves it out)
  presence = "MineFire"        (on a mesh of the look, a wall box, or a collection: on each mesh and wall in it, unless
  presence = "!MineFire"       one says its own) a piece there only while that campaign flag is set ("!": while it
                               is not): drawn from its own file, piece-<flag>.glb (piece-not-<flag>.glb), shown and
                               hidden as the flag changes; a solid piece keeps Link out of its bounds while it is
                               there (game/mods/campaign-maps/docs/map.md, Pieces): a gate, a wall, a room's walls of a whole dungeon
  prop = "<id>"                (on an empty) the campaign's own prop data/props/<id>/ (props.py, game/mods/campaign-maps/docs/props.md)
                               standing there, turned and sized as the empty: its meshes drawn as the map's own look
                               (its presence, lens and room passed on), solid as its prop.json says; the empty itself
                               is no node of the map
  game_texture = "<name>"      (on a material) it wears the game's own texture of that name (game/mods/campaign-maps/tools/build_kit.py):
                               look.glb names it `game:<name>`, the player's game supplies it; a name ending in _Alb
                               wears the game's maps beside it too (_Nrm its bumps, _Rgh its roughness, _AO its
                               shade, _Emc its glow: those the game has), unless game_maps = 0 (or a list of the
                               suffixes to wear, "Nrm Rgh")
Lens of Truth: lens = "shown" (on an actor, a mesh, a wall, a lamp or a collection) there only while Link sees
through the Lens of Truth, lens = "hidden" gone while he does: the presence @Lens (the game's own flag
PlayerStatus.IsActiveGlassTruth), its pieces' file piece-Lens.glb (game/mods/campaign-maps/docs/map.md, Pieces).
Rooms: a collection with a custom property room = "<Name>" (letters and digits) is a room of the map (game/mods/campaign-maps/docs/map.md,
Rooms): its meshes drawn from their own file, room-<Name>.glb, only while Link is within `near` metres of it (40 when
left out: a dungeon's far rooms let go), and moved, turned and shown from code or by a flag:
  near = 30                    how near Link loads and draws it (metres from its bounds)
  pivot = "<empty's name>"     the point it turns about (an empty in it; its bounds' middle when left out)
  moves = 1                    its walls and meshes follow it as it moves and turns (kept out by the runtime, as a
                               piece's): left out, they are the map's collision, fixed
  when = {"Flag": "Anim"}      that animation played when that campaign flag is set (and at its end from the start,
                               the flag already set)
  its animations               the actions named "<Name>.<Anim>" on its pivot empty (their keyframes on its location
                               and rotation): sampled 10 times a second, each a move and turn of the whole room from
                               where it stands
Scatter: a particle system (Object rendering) whose object is an empty with `actor` scatters that actor: each
particle a placement (its place, its turn about up, its size), the empty's custom properties each one's; the empty
itself is not placed, nor an emitter with `scatter = 1` (a mesh only to scatter from). map_kit's `scatter`.
The map's light, from its lights (game/mods/campaign-maps/docs/map.md, Light):
  a Sun                        the light through the day: its keyframes (frames_per_hour frames an hour, a scene
                               property, 10 when left out: frame 120 is noon) each a key of its direction, Color and
                               Strength; with no keyframe, the same light all day (a cave)
  the World's colour           the light from everywhere under it: the Background's Color and Strength (keyed the same)
  a Point light                a lamp: its Color, its Power (W) over 4 pi its strength at 1 m, its Custom Distance
                               (or a custom property range, metres) where its light ends; with presence = "<flag>",
                               lit only while that flag says so (a torch lit by a switch); with hours = "18-6", lit
                               only from 18:00 to 6:00 by the game's clock (a lantern lit at dusk, out in the morning)
Written into map.glb as nodes of their own: the Sun's keys as `sun`, each lamp as `lamp` (the runtime's
gfx.world.setLight and setLamps), each navmesh area's triangles as `nav` (x, y, z of the game's axes, nine numbers a
triangle).
A mesh's colour attribute named Bake is its light baked in (map_kit.bake_ao: the light from everywhere that reaches it),
written into look.glb as its vertex colours, which Longshot multiplies into its colour.
Metres; Blender's Z up is written +Y up, as the game's maps are. Beside map.glb, look.glb: the look's meshes alone,
which the game draws."""

import json
import math
import os
import re
import struct

import contextlib
import importlib

import bpy


def _catalog():
    """The catalog submod's tools (game/campaign-tools/catalog/tools/catalog.py: the game's models shown in Blender), when it is there:
    already imported, or beside this submod in its campaign. The maps never need it: with none, nothing of a catalog is
    in the scene to take away."""
    try:
        return importlib.import_module("catalog")
    except ImportError:
        pass
    here = os.path.dirname(os.path.abspath(__file__))
    tools = os.path.normpath(os.path.join(here, "..", "..", "catalog", "tools"))
    if os.path.isfile(os.path.join(tools, "catalog.py")):
        import sys

        sys.path.insert(0, tools)
        return importlib.import_module("catalog")
    return None


# (None: no catalog submod beside the maps; a test sets it None to export as if there were none)
catalog = _catalog()

import props  # noqa: E402

# (the colour attribute holding a mesh's baked light, written as its vertex colours: map_kit.bake_ao)
BAKE = "Bake"
KINDS = ("actor", "pickup", "shelf", "start", "exit", "join", "wall", "water", "turf")
# (the game's turf kinds a turf area may name: map_kit.TURF_KINDS)
TURF_KINDS = ("Default", "Fresh", "FreshHalf")
# (the game's bodies drawn to check a map's collision, game/mods/campaign-maps/tools/bodies.py: the player's game's, never exported)
PREVIEW = "game_body"
# (a piece's flag: a campaign flag, "!" before it for while it is not set)
PRESENCE = re.compile(r"^!?([A-Za-z][A-Za-z0-9_]{0,63}|@Lens)$")
# (the lens: `lens = "shown"` is there only while Link sees through the Lens of Truth, "hidden" gone while he does;
# written as the reserved presence @Lens, the game's own flag to the reader)
LENS_PRESENCE = {"shown": "@Lens", "hidden": "!@Lens"}
# (a room's name and an animation's)
ROOM = re.compile(r"^[A-Za-z][A-Za-z0-9]{0,31}$")
ROOM_FPS = 10


# (a material's game maps beside its colour: the suffix, the glTF slot, read as data)
GAME_MAPS = (("Nrm", "normalTexture"), ("Rgh", "metallicRoughnessTexture"), ("AO", "occlusionTexture"), ("Emc", "emissiveTexture"))
FRAMES_PER_HOUR = 10


def _hex(c):
    """A linear Blender colour as #rrggbb in sRGB (what setLight and setLamps take)."""

    def s(v):
        v = max(0.0, min(1.0, float(v)))
        return v * 12.92 if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055

    return "#" + "".join(f"{round(s(v) * 255):02x}" for v in c[:3])


def _game(v):
    """A point of Blender's (Z up) in the game's axes (Y up), as the glTF export writes it."""
    return [round(v[0], 4), round(v[2], 4), round(-v[1], 4)]


def _keyed_frames(*ids):
    """The frames any of these datablocks (objects, lights, worlds, their node trees) has a keyframe at."""
    frames = set()
    for idb in ids:
        ad = getattr(idb, "animation_data", None) if idb is not None else None
        a = ad.action if ad else None
        if not a:
            continue
        curves = list(getattr(a, "fcurves", []) or [])
        for layer in getattr(a, "layers", []):
            for strip in layer.strips:
                for bag in strip.channelbags:
                    curves.extend(bag.fcurves)
        for fc in curves:
            frames.update(round(k.co[0]) for k in fc.keyframe_points)
    return frames


def _ambient(scene):
    """The World's Background colour and strength, linear (white 0.45 with no world)."""
    w = scene.world
    if w is None:
        return (1.0, 1.0, 1.0), 0.45
    if w.node_tree:
        bg = next((n for n in w.node_tree.nodes if n.type == "BACKGROUND"), None)
        if bg is not None:
            return tuple(bg.inputs["Color"].default_value[:3]), float(bg.inputs["Strength"].default_value)
    return tuple(w.color[:3]), 1.0


def sun_keys(scene):
    """The map's light through the day from its Sun (and the World), as map.json's light keys: [] with no Sun."""
    suns = [ob for ob in scene.objects if ob.type == "LIGHT" and ob.data.type == "SUN" and PREVIEW not in ob.keys()]
    if not suns:
        return []
    if len(suns) > 1:
        raise ValueError(f"the map cannot be exported:\n  one Sun a map ({', '.join(o.name for o in suns)})")
    sun = suns[0]
    world = scene.world
    fph = float(scene.get("frames_per_hour", FRAMES_PER_HOUR))
    frames = sorted(_keyed_frames(sun, sun.data, world, world.node_tree if world else None)) or [scene.frame_current]
    keep = scene.frame_current
    keys, hours = [], set()
    try:
        for f in frames:
            hour = round((f / fph) % 24, 3)
            if hour in hours:
                continue
            hours.add(hour)
            scene.frame_set(f)
            m = sun.matrix_world
            t = (m[0][2], m[1][2], m[2][2])  # (its +Z: toward the sun, a sun shining along its -Z)
            n = math.sqrt(sum(v * v for v in t)) or 1.0
            gx, gy, gz = t[0] / n, t[2] / n, -t[1] / n
            amb, amb_strength = _ambient(scene)
            keys.append(
                {
                    "hour": hour,
                    "elevation": round(math.degrees(math.asin(max(-1.0, min(1.0, gy)))), 2),
                    "azimuth": round(math.degrees(math.atan2(gx, gz)), 2),
                    "color": _hex(sun.data.color),
                    "strength": round(min(4.0, max(0.0, sun.data.energy)), 3),
                    "ambient": _hex(amb),
                    "ambientStrength": round(min(4.0, max(0.0, amb_strength)), 3),
                }
            )
    finally:
        scene.frame_set(keep)
    if len(keys) > 24:
        raise ValueError(f"the map cannot be exported:\n  the Sun has {len(keys)} keys: 24 at most (one an hour)")
    return sorted(keys, key=lambda k: k["hour"])


def lamp_hours(v):
    """A lamp's `hours` ("18-6", or two numbers) as [from, to], 0 to 24; None when left out or not of that form."""
    if v is None:
        return None
    try:
        parts = [float(x) for x in (str(v).split("-") if isinstance(v, str) else list(v))]
    except (TypeError, ValueError):
        return None
    if len(parts) != 2 or not all(0 <= h <= 24 for h in parts) or parts[0] % 24 == parts[1] % 24:
        return None
    return [round(h % 24, 2) for h in parts]


def lamps(scene):
    """The map's lamps from its Point lights: each its place (the game's axes), colour, strength at 1 m, range and
    presence."""
    out = []
    for ob in scene.objects:
        if ob.type != "LIGHT" or ob.data.type == "SUN" or PREVIEW in ob.keys():
            continue
        li = ob.data
        strength = li.energy / (4 * math.pi)
        if getattr(li, "use_custom_distance", False):
            reach = li.cutoff_distance
        elif "range" in ob.keys():
            reach = float(ob["range"])
        else:
            reach = math.sqrt(max(strength, 0.0) / 0.02)  # (where its light is a fiftieth)
        lamp = {
            "color": _hex(li.color),
            "strength": round(min(16.0, max(0.0, strength)), 3),
            "range": round(min(100.0, max(0.1, reach)), 2),
        }
        hours = lamp_hours(ob.get("hours"))
        if hours:
            lamp["hours"] = hours
        out.append((ob.name, _game(ob.matrix_world.translation), lamp, ob.get("presence")))
    return out


def is_nav_area(ob):
    """Whether `ob` is a navmesh area's stand-in (`navmesh = 1` on a mesh: map_kit.nav_area): data only."""
    return ob.type == "MESH" and "navmesh" in ob.keys() and ob["navmesh"] == 1


def nav_areas(scene):
    """The scene's navmesh areas (`navmesh = 1` meshes): each its name and its triangles, as it is in the scene
    (modifiers applied), the game's axes, nine numbers a triangle."""
    depsgraph = bpy.context.evaluated_depsgraph_get()
    out = []
    for ob in scene.objects:
        if PREVIEW in ob.keys() or not is_nav_area(ob):
            continue
        ev = ob.evaluated_get(depsgraph)
        mesh = ev.to_mesh()
        try:
            mesh.calc_loop_triangles()
            m = ev.matrix_world
            flat = []
            for t in mesh.loop_triangles:
                for i in t.vertices:
                    flat.extend(_game(m @ mesh.vertices[i].co))
        finally:
            ev.to_mesh_clear()
        if flat:
            out.append((ob.name, flat))
    return out


def write_light(path, scene):
    """map.glb at `path` given the scene's light and data: a node `sun` holding its keys, a node a lamp (`lamp`, at its
    place), a node a room, a node a navmesh area (`nav`, its triangles), each a root of the scene. How many nodes it
    added."""
    keys, ls, rs, ns = sun_keys(scene), lamps(scene), rooms(scene), nav_areas(scene)
    if not keys and not ls and not rs and not ns:
        return 0
    with open(path, "rb") as f:
        data = f.read()
    jlen = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20 : 20 + jlen])
    rest = data[20 + jlen :]
    nodes = doc.setdefault("nodes", [])
    roots = doc["scenes"][doc.get("scene", 0)].setdefault("nodes", [])
    added = []
    if keys:
        added.append({"name": "Sun", "extras": {"sun": keys}})
    for name, at, lamp, presence in ls:
        extras = {"lamp": lamp} if presence is None else {"lamp": lamp, "presence": str(presence)}
        added.append({"name": name, "translation": at, "extras": extras})
    for name, pivot, room in rs:
        added.append({"name": name, "translation": pivot, "extras": {"room": room}})
    for name, flat in ns:
        added.append({"name": name, "extras": {"nav": flat}})
    for n in added:
        nodes.append(n)
        roots.append(len(nodes) - 1)
    _write_glb(path, doc, rest)
    return len(added)


def _write_glb(path, doc, rest):
    j = json.dumps(doc, separators=(",", ":")).encode()
    j += b" " * (-len(j) % 4)
    out = struct.pack("<4sII", b"glTF", 2, 12 + 8 + len(j) + len(rest)) + struct.pack("<II", len(j), 0x4E4F534A) + j + rest
    with open(path, "wb") as f:
        f.write(out)


def piece_key(presence):
    """The file a piece's presence names, without its folder: piece-<flag>.glb, or piece-not-<flag>.glb."""
    word = presence.lstrip("!").lstrip("@")
    return "piece-" + ("not-" if presence.startswith("!") else "") + word + ".glb"


def stamp_collections(scene):
    """Each object in a collection with a custom property presence (or one of its sub-collections) given that
    presence, unless it has its own: the objects stamped, to take it back after the export."""
    stamped = []

    def walk(col, inherited, room):
        here = col.get("presence", LENS_PRESENCE.get(str(col.get("lens")), inherited))
        room = col.get("room", room)
        for ob in col.objects:
            # (its own lens its presence; else the collection's)
            own = LENS_PRESENCE.get(str(ob.get("lens"))) if "lens" in ob.keys() else None
            if "presence" not in ob.keys() and (own or here) is not None:
                ob["presence"] = own or here
                stamped.append((ob, "presence"))
            if room is not None and "room" not in ob.keys():
                ob["room"] = room
                stamped.append((ob, "room"))
        for child in col.children:
            walk(child, here, room)

    walk(scene.collection, None, None)
    return stamped


def room_collections(scene):
    """The scene's rooms: each collection with a custom property room, by its name."""
    out = {}

    def walk(col):
        if "room" in col.keys():
            out[str(col["room"])] = col
        for child in col.children:
            walk(child)

    walk(scene.collection)
    return out


def _room_objects(col):
    obs = list(col.objects)
    for child in col.children:
        obs.extend(_room_objects(child))
    return obs


def _angles(r3):
    """A rotation of Blender's (3x3) as the game's yaw, pitch and roll (degrees: R = Ry(yaw) Rx(-pitch) Rz(roll), the
    game's), taken from Blender's Z up to the game's Y up."""
    from mathutils import Matrix

    # (Blender's axes to the game's: x, z, -y)
    c = Matrix(((1, 0, 0), (0, 0, 1), (0, -1, 0)))
    r = c @ r3 @ c.transposed()
    # (forward, the third column: (sin yaw cos pitch, sin pitch, cos yaw cos pitch))
    fx, fy, fz = r[0][2], r[1][2], r[2][2]
    pitch = math.degrees(math.asin(max(-1.0, min(1.0, fy))))
    if abs(fy) > 0.9999:
        yaw, roll = math.degrees(math.atan2(-r[2][0], r[0][0])), 0.0
    else:
        yaw = math.degrees(math.atan2(fx, fz))
        roll = math.degrees(math.atan2(r[1][0], r[1][1]))
    return [round(yaw, 3), round(pitch, 3), round(roll, 3)]


def rooms(scene):
    """Each room's node: its name, near, moves, pivot (the game's axes), bounds, animations (keys of the pivot's place
    from its rest and its turn) and `when`."""
    from mathutils import Vector

    out = []
    for name, col in sorted(room_collections(scene).items()):
        obs = [o for o in _room_objects(col) if PREVIEW not in o.keys()]
        meshes = [o for o in obs if o.type == "MESH"]
        lo, hi = [math.inf] * 3, [-math.inf] * 3
        for o in meshes:
            for corner in o.bound_box:
                p = _game(o.matrix_world @ Vector(corner))
                for k in range(3):
                    lo[k], hi[k] = min(lo[k], p[k]), max(hi[k], p[k])
        if not meshes:
            lo = hi = [0.0, 0.0, 0.0]
        pivot_ob = scene.objects.get(str(col["pivot"])) if "pivot" in col.keys() else None
        pivot = _game(pivot_ob.matrix_world.translation) if pivot_ob else [round((lo[k] + hi[k]) / 2, 4) for k in range(3)]
        room = {"name": name, "near": float(col.get("near", 40)), "bounds": {"min": [round(v, 3) for v in lo], "max": [round(v, 3) for v in hi]}}
        if col.get("moves"):
            room["moves"] = True
        if "when" in col.keys():
            room["when"] = {str(k): str(v) for k, v in dict(col["when"]).items()}
        anims = {}
        if pivot_ob is not None:
            ad = pivot_ob.animation_data or pivot_ob.animation_data_create()
            keep, keep_frame = ad.action, scene.frame_current
            # (its rest: where it stands with no animation, the room as modelled)
            ad.action = None
            scene.frame_set(keep_frame)
            rest_at = _game(pivot_ob.matrix_world.translation)
            rest_rot = pivot_ob.matrix_world.to_3x3().normalized()
            try:
                for act in [a for a in bpy.data.actions if a.name.startswith(name + ".")]:
                    ad.action = act
                    if hasattr(ad, "action_slot") and getattr(act, "slots", None) and len(act.slots) and ad.action_slot is None:
                        ad.action_slot = act.slots[0]
                    f0, f1 = (round(v) for v in act.frame_range)
                    fps = scene.render.fps / scene.render.fps_base
                    keys, t = [], 0.0
                    while True:
                        f = f0 + t * fps
                        scene.frame_set(int(f), subframe=f - int(f))
                        at = _game(pivot_ob.matrix_world.translation)
                        # (the turn from its rest, about the pivot, in the scene's axes)
                        rot = _angles(pivot_ob.matrix_world.to_3x3().normalized() @ rest_rot.inverted())
                        keys.append([round(t, 3)] + [round(at[k] - rest_at[k], 4) for k in range(3)] + rot)
                        if f >= f1 - 1e-6:
                            break
                        t = min(t + 1.0 / ROOM_FPS, (f1 - f0) / fps)
                    anims[act.name.split(".", 1)[1]] = {"length": keys[-1][0], "keys": keys}
            finally:
                ad.action = keep
                scene.frame_set(keep_frame)
        if anims:
            room["anims"] = anims
        out.append((f"Room{name}", pivot, room))
    return out


def check(scene):
    """What is wrong with the scene for a map: each problem a line (an empty list when none)."""
    bad, starts = [], 0
    for ob in scene.objects:
        if PREVIEW in ob.keys():
            continue
        if ob.type == "LIGHT" and "hours" in ob.keys() and lamp_hours(ob["hours"]) is None:
            bad.append(f'{ob.name}: hours = "{ob["hours"]}" is not two different hours, "from-to" (0 to 24: "18-6")')
        kinds = [k for k in KINDS if k in ob.keys()]
        if len(kinds) > 1:
            bad.append(f"{ob.name}: is both {' and '.join(kinds)}: one kind an object")
        if "actor" in kinds and ob.type == "MESH" and len(ob.data.vertices) > 8:
            bad.append(f"{ob.name}: a placed actor is an empty or a stand-in box, not a mesh of the game's")
        if "turf" in kinds and ob["turf"] not in TURF_KINDS:
            bad.append(f"{ob.name}: turf is one of {', '.join(TURF_KINDS)}")
        if "turf" in kinds and ob.type != "MESH":
            bad.append(f"{ob.name}: turf is a flat mesh (map_kit.turf_area): its rectangle is where the grass grows")
        if "navmesh" in ob.keys():
            v = ob["navmesh"]
            if v not in (0, 1) or isinstance(v, float):
                bad.append(f"{ob.name}: navmesh is 1 (a mesh: walkable ground of the navmesh) or 0 (left out of it)")
            elif v == 1 and (ob.type != "MESH" or kinds or any(k in ob.keys() for k in ("presence", "lens", "room", "solid"))):
                bad.append(f"{ob.name}: navmesh = 1 is a mesh of its own (map_kit.nav_area): no other kind, presence, lens, room or solid")
            elif v == 0 and not (ob.type == "MESH" or "wall" in kinds) or v == 0 and any(k in kinds for k in ("actor", "pickup", "shelf", "start", "exit", "join", "water", "turf")):
                bad.append(f"{ob.name}: navmesh = 0 is on a wall or a mesh of the look (a solid left out of the navmesh)")
        if "presets" in ob.keys() and ("wall" not in kinds or not isinstance(ob["presets"], str)):
            bad.append(f"{ob.name}: presets is a wall's: the game's material presets of its surface, by name (\"HotStone\")")
        if "start" in kinds:
            starts += 1
        if "exit" in kinds and ":" not in str(ob["exit"]):
            bad.append(f"{ob.name}: exit is \"<map>:<arrival>\"")
        if ob.type == "LIGHT" and "range" in ob.keys() and not (isinstance(ob["range"], (int, float)) and ob["range"] > 0):
            bad.append(f"{ob.name}: range is the metres its light reaches")
        if "lens" in ob.keys():
            if ob["lens"] not in LENS_PRESENCE:
                bad.append(f"{ob.name}: lens is \"shown\" (seen only through the Lens of Truth) or \"hidden\" (gone through it)")
            elif ob.get("presence") != LENS_PRESENCE[ob["lens"]]:
                bad.append(f"{ob.name}: lens and presence both: one flag an object (the lens is its presence)")
        if "presence" in ob.keys():
            v = ob["presence"]
            if not isinstance(v, str) or not PRESENCE.match(v):
                bad.append(f"{ob.name}: presence is a campaign flag, \"!\" before it for while it is not set")
            elif ob.type == "MESH" and any(k in kinds for k in ("start", "exit", "join", "water", "turf")):
                bad.append(f"{ob.name}: a {kinds[0]} is not a piece by a flag (an exit is open by its flag: open)")
    for name, col in room_collections(scene).items():
        if not ROOM.match(name):
            bad.append(f"{col.name}: room is a name of letters and digits (up to 32), a letter first")
        if "pivot" in col.keys() and scene.objects.get(str(col["pivot"])) not in _room_objects(col):
            bad.append(f"{col.name}: pivot names no object of the room")
        if "when" in col.keys():
            try:
                pairs = list(dict(col["when"]).items())
            except (TypeError, ValueError):
                pairs = None
            if pairs is None or not all(PRESENCE.match(str(k)) and not str(k).startswith("!") and ROOM.match(str(v)) for k, v in pairs):
                bad.append(f"{col.name}: when is {{\"<Flag>\": \"<animation>\"}}")
    if starts == 0:
        bad.append("no arrival point (an empty with a custom property start = \"<name>\")")
    return bad


def looks(scene):
    """The scene's look: every mesh that is none of the kinds (the campaign's own meshes, drawn in the map) and no
    piece (a mesh there by a flag: drawn from its own file)."""
    return [ob for ob in _meshes(scene) if "presence" not in ob.keys() and "room" not in ob.keys()]


def pieces(scene):
    """The look's pieces by their file: the meshes there by a flag, each file's (piece_key)."""
    out = {}
    for ob in _meshes(scene):
        if "presence" in ob.keys():
            out.setdefault(piece_key(str(ob["presence"])), []).append(ob)
    return out


def _meshes(scene):
    return [
        ob
        for ob in scene.objects
        if ob.type == "MESH" and not any(k in ob.keys() for k in KINDS) and PREVIEW not in ob.keys() and not is_nav_area(ob)
    ]


def _glb(path, objects):
    bpy.ops.object.select_all(action="DESELECT")
    for ob in objects:
        ob.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        export_extras=True,
        export_yup=True,
        export_apply=True,
        use_selection=True,
        export_cameras=False,
        export_lights=False,
        export_animations=False,
        export_materials="EXPORT",
        # (the light baked into each mesh, its colour attribute Bake: map_kit.bake_ao; a mesh without it is white)
        export_vertex_color="NAME",
        export_vertex_color_name=BAKE,
    )
    bpy.ops.object.select_all(action="DESELECT")
    wear_game_textures(path)


# (a scattered actor's size kept only when it is this far from 1)
SCATTER_SIZE = 0.02


def scatter(scene):
    """The game's actors scattered by a particle system (game/mods/campaign-maps/docs/map.md, Scatter): each instance of a particle
    system whose object is an empty with `actor` (the template: its custom properties are each placement's) made an
    empty of its own where the particle is, turned about up as it is, sized as it is; the template and an emitter
    with `scatter = 1` (a mesh only to scatter from) left out of the map. What it made and marked, to take away after."""
    from mathutils import Vector

    made, marked = [], []
    templates, emitters = set(), []
    for ob in scene.objects:
        for ps in getattr(ob, "particle_systems", []):
            t = ps.settings.instance_object if ps.settings.render_type == "OBJECT" else None
            if t is not None and "actor" in t.keys():
                templates.add(t)
                emitters.append(ob)
    if not templates:
        return made, marked
    depsgraph = bpy.context.evaluated_depsgraph_get()
    count = {}
    for inst in depsgraph.object_instances:
        if not inst.is_instance or inst.parent is None or inst.instance_object is None:
            continue
        template = inst.instance_object.original
        emitter = inst.parent.original
        if template not in templates or emitter not in emitters:
            continue
        m = inst.matrix_world.copy()
        k = count.get((emitter.name, template.name), 0)
        count[(emitter.name, template.name)] = k + 1
        ob = bpy.data.objects.new(f"{emitter.name}.{template.name}.{k}", None)
        ob.empty_display_type = "SINGLE_ARROW"
        ob.location = m.translation
        # (turned about up as the particle is: the heading of its axis lying flattest; standing as the hand-placed
        # empties do)
        r = m.to_3x3()
        x = min((r @ Vector(a) for a in ((1, 0, 0), (0, 1, 0), (0, 0, 1))), key=lambda v: abs(v.z) / max(v.length, 1e-9))
        ob.rotation_euler = (math.radians(-90), 0, math.atan2(x.y, x.x))
        size = m.to_scale().x
        if abs(size - 1) > SCATTER_SIZE:
            ob.scale = (size, size, size)
        for key in template.keys():
            if key != PREVIEW:
                ob[key] = template[key]
        scene.collection.objects.link(ob)
        made.append(ob)
    for ob in list(templates) + [e for e in emitters if e.get("scatter")]:
        if PREVIEW not in ob.keys():
            ob[PREVIEW] = 1
            marked.append(ob)
    return made, marked


# (the mark the catalog submod's build puts on every data-block of the game's libraries: one this file holds as its
# own was appended or made local, the game's own data, which no export may carry; read here too, so a map without the
# catalog submod beside it refuses it all the same)
GAME_DATA = "longshot_catalog"


def refuse_game_data():
    """Raises ValueError naming the game's data-blocks this file holds as its own (appended from the catalog's
    libraries), before anything is written (game/campaign-tools/catalog/docs/catalog.md, "Appended by mistake")."""
    if catalog is not None:
        catalog.refuse_appended()
        return
    found = [f"{k[:-1]} {d.name}" for k in ("objects", "meshes", "materials", "images", "collections")
             for d in getattr(bpy.data, k)
             if d.library is None and d.override_library is None and GAME_DATA in d.keys()]
    if found:
        raise ValueError(f"{len(found)} of the game's data-blocks are this file's own (appended from the catalog): "
                         f"remove them and link them instead: {', '.join(found[:20])}")


def export(asset_dir, scene=None):
    """map.glb in `asset_dir` from the scene (the current one), and look.glb, its look alone (what the game draws:
    no walls, ways out or empties): map.glb's path. Refuses a scene `check` finds wrong."""
    scene = scene or bpy.context.scene
    # (the game's models and pictures a catalog shows (catalog.py) taken away first: nothing of the game's is exported)
    refuse_game_data()
    with catalog.away(scene) if catalog else contextlib.nullcontext():
        return _export_stamped(asset_dir, scene)


def _export_stamped(asset_dir, scene):
    stamped = stamp_collections(scene)
    scattered, marked = scatter(scene)
    # (the campaign's props (props.py): each prop empty's meshes made where it stands, as the map's own look)
    made = props.place(scene, asset_dir)
    try:
        return _export(asset_dir, scene)
    finally:
        props.take_away(*made)
        for ob, key in stamped:
            if key in ob.keys():
                del ob[key]
        for ob in marked:
            del ob[PREVIEW]
        for ob in scattered:
            bpy.data.objects.remove(ob)


def _export(asset_dir, scene):
    bad = check(scene)
    if bad:
        raise ValueError("the map cannot be exported:\n  " + "\n  ".join(bad))
    out = os.path.join(asset_dir, "map.glb")
    # (the map file: everything but the look's details, the meshes that are no solid (solid = 0): they draw, they hold
    # nothing, and the runtime reads map.glb whole at its start, within a frame's budget. A piece is in it, solid or
    # not: its presence says which file draws it)
    bpy.ops.object.select_all(action="DESELECT")
    for ob in scene.objects:
        if PREVIEW not in ob.keys() and not (ob in looks(scene) and ob.get("solid") == 0) and not is_nav_area(ob):
            ob.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=out,
        export_format="GLB",
        export_extras=True,
        export_yup=True,
        export_apply=True,
        use_selection=True,
        export_cameras=False,
        export_lights=False,
        export_animations=False,
        export_materials="EXPORT",
        export_vertex_color="NONE",
    )
    # (its light: the Sun's keys and the lamps, nodes of their own)
    write_light(out, scene)
    # (the look alone, at the same place: the runtime draws it at the map's origin)
    _glb(os.path.join(asset_dir, "look.glb"), looks(scene))
    # (each piece's file, at the same place: the runtime shows it while its flag says so; a file of a piece no longer
    # in the scene taken away)
    made = pieces(scene)
    for key, objects in made.items():
        _glb(os.path.join(asset_dir, key), objects)
    # (each room's meshes, those no piece's, in its own file: drawn while Link is near)
    for name in room_collections(scene):
        meshes = [ob for ob in _meshes(scene) if ob.get("room") == name and "presence" not in ob.keys()]
        if meshes:
            _glb(os.path.join(asset_dir, f"room-{name}.glb"), meshes)
            made[f"room-{name}.glb"] = meshes
    for old in os.listdir(asset_dir):
        if (old.startswith("piece-") or old.startswith("room-")) and old.endswith(".glb") and old not in made:
            os.remove(os.path.join(asset_dir, old))
    # (the look again, cut for the game's own renderer)
    look_pieces(asset_dir, scene)
    return out


def wear_game_textures(path):
    """The glb at `path` rewritten so each material with a custom property game_texture wears that texture of the
    game's: an image `game:<name>` (no bytes: the player's game supplies them), repeated. How many it wears."""
    with open(path, "rb") as f:
        data = f.read()
    jlen = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20 : 20 + jlen])
    rest = data[20 + jlen :]
    worn = 0
    for m in doc.get("materials", []):
        name = (m.get("extras") or {}).get("game_texture")
        if not name:
            continue
        images = doc.setdefault("images", [])
        textures = doc.setdefault("textures", [])
        if not doc.get("samplers"):
            doc["samplers"] = [{"wrapS": 10497, "wrapT": 10497}]
        # (one image and texture a name: the game's texture read once however many materials wear it)
        uri = "game:" + name
        t = next((k for k, tx in enumerate(textures) if images[tx["source"]].get("uri") == uri), None)
        if t is None:
            images.append({"uri": uri})
            textures.append({"source": len(images) - 1, "sampler": 0})
            t = len(textures) - 1
        m.setdefault("pbrMetallicRoughness", {})["baseColorTexture"] = {"index": t}
        worn += 1
        # (the game's maps beside its colour, those it has: a map the player's game lacks is left out there)
        which = (m.get("extras") or {}).get("game_maps", 1)
        if not name.endswith("_Alb") or which == 0:
            continue
        wanted = [s for s, _ in GAME_MAPS] if which == 1 else str(which).replace(",", " ").split()
        for suffix, slot in GAME_MAPS:
            if suffix not in wanted or (slot in m or slot in m.get("pbrMetallicRoughness", {})):
                continue
            k = texture_of(images, textures, "game:" + name[: -len("Alb")] + suffix)
            if slot == "metallicRoughnessTexture":
                # (the game's roughness is one channel, read as grey: as roughness, never metal; and as the game has it:
                # glTF multiplies the map by roughnessFactor, and Blender's default 0.5 halved it, the ground glossy)
                m["pbrMetallicRoughness"][slot] = {"index": k}
                m["pbrMetallicRoughness"]["metallicFactor"] = 0
                m["pbrMetallicRoughness"]["roughnessFactor"] = 1
            else:
                m[slot] = {"index": k}
                if slot == "emissiveTexture" and not any(m.get("emissiveFactor", [0, 0, 0])):
                    m["emissiveFactor"] = [1, 1, 1]
    if not worn:
        return 0
    _write_glb(path, doc, rest)
    return worn


def texture_of(images, textures, uri):
    """The texture of the image `uri`, added once (repeated: sampler 0)."""
    t = next((k for k, tx in enumerate(textures) if images[tx["source"]].get("uri") == uri), None)
    if t is None:
        images.append({"uri": uri})
        textures.append({"source": len(images) - 1, "sampler": 0})
        t = len(textures) - 1
    return t


def material_color(mat):
    """A material's base colour as `#rrggbb`, 0..255 of its linear values (Blender's Principled Base Color, else its
    viewport colour): the tint Longshot writes in a look piece's vertex colour (content.model `color`)."""
    bsdf = mat.node_tree.nodes.get("Principled BSDF") if mat.use_nodes and mat.node_tree else None
    rgb = tuple(bsdf.inputs["Base Color"].default_value)[:3] if bsdf else tuple(mat.diffuse_color)[:3]
    return "#" + "".join(f"{max(0, min(255, round(c * 255))):02x}" for c in rgb)


# (the look as the game's own models: cells this many metres a side, so a piece's positions and UVs fit the game's
# half floats: within 8 m of its origin, millimetres)
LOOK_CELL = 16.0
LOOK_DIR = "look"


def look_pieces(asset_dir, scene):
    """The look cut for the game's renderer: its meshes' faces by material and by LOOK_CELL cell, each group one glb in
    `look/` (its origin the cell's centre at the group's lowest point, its UVs moved by whole tiles towards 0), and
    `look/pieces.json` listing them: file, material, the game texture it wears, its tint (`#rrggbb`), the game
    texture it wears where the game draws it (`look`, when the material names one) and where it stands (the game's axes, metres, as map.glb's). Longshot's content stage puts each in a copy of one game model,
    wearing the set's textures and its tint in the vertex colour (src/game-look.ts), drawn by the game
    (game/mods/campaign-maps/docs/map.md, The look as the game's models). The pieces of flags and rooms stay the world layer's."""
    import bmesh

    out_dir = os.path.join(asset_dir, LOOK_DIR)
    os.makedirs(out_dir, exist_ok=True)
    groups = {}
    depsgraph = bpy.context.evaluated_depsgraph_get()
    for ob in looks(scene):
        ev = ob.evaluated_get(depsgraph)
        me = ev.to_mesh()
        me.calc_loop_triangles()
        uv = me.uv_layers.active.data if me.uv_layers.active else None
        mw = ob.matrix_world
        nm = mw.to_3x3().inverted().transposed()
        corner_normals = [c.vector for c in me.corner_normals] if hasattr(me, "corner_normals") else None
        for tri in me.loop_triangles:
            slot = ob.material_slots[tri.material_index] if tri.material_index < len(ob.material_slots) else None
            mat = slot.material if slot else None
            if mat is None or not mat.get("game_texture"):
                continue
            pts = [mw @ me.vertices[v].co for v in tri.vertices]
            c = (pts[0] + pts[1] + pts[2]) / 3
            key = (mat.name, math.floor(c.x / LOOK_CELL), math.floor(c.y / LOOK_CELL))
            g = groups.setdefault(key, {"mat": mat, "tris": []})
            ns = [(nm @ (corner_normals[l] if corner_normals else tri.normal)).normalized() for l in tri.loops]
            uvs = [tuple(uv[l].uv) if uv else (0.0, 0.0) for l in tri.loops]
            g["tris"].append((pts, ns, uvs))
        ev.to_mesh_clear()
    listed = []
    names = {}
    for (mname, cx, cy), g in sorted(groups.items(), key=lambda kv: kv[0]):
        tris = g["tris"]
        ox, oy = (cx + 0.5) * LOOK_CELL, (cy + 0.5) * LOOK_CELL
        oz = min(p.z for t in tris for p in t[0])
        du = math.floor(min(u for t in tris for (u, _) in t[2]))
        dv = math.floor(min(v for t in tris for (_, v) in t[2]))
        k = names[mname] = names.get(mname, 0) + 1
        name = f"{mname}-{k}"
        me = bpy.data.meshes.new(name)
        bm = bmesh.new()
        uvl = bm.loops.layers.uv.new("UVMap")
        normals = []
        for pts, ns, uvs in tris:
            vs = [bm.verts.new((p.x - ox, p.y - oy, p.z - oz)) for p in pts]
            try:
                f = bm.faces.new(vs)
            except ValueError:
                continue
            for loop, (u, v), n in zip(f.loops, uvs, ns):
                loop[uvl].uv = (u - du, v - dv)
                normals.append(n)
        bm.to_mesh(me)
        bm.free()
        me.normals_split_custom_set(normals)
        me.materials.append(g["mat"])
        ob = bpy.data.objects.new(name, me)
        scene.collection.objects.link(ob)
        try:
            path = os.path.join(out_dir, name + ".glb")
            bpy.ops.object.select_all(action="DESELECT")
            ob.select_set(True)
            bpy.ops.export_scene.gltf(
                filepath=path, export_format="GLB", export_yup=True, export_apply=True, use_selection=True,
                export_cameras=False, export_lights=False, export_animations=False, export_materials="EXPORT",
                export_extras=True, export_vertex_color="NONE", export_tangents=True,
            )
            wear_game_textures(path)
        finally:
            bpy.data.objects.remove(ob)
            bpy.data.meshes.remove(me)
        listed.append({
            "file": f"{LOOK_DIR}/{name}.glb",
            "material": mname,
            "texture": g["mat"]["game_texture"],
            # (its tint: the material's base colour, as the glTF's baseColorFactor the world layer multiplies)
            "color": material_color(g["mat"]),
            # (the game albedo it wears where the game draws it, when not its own: game_material's `look`)
            **({"look": g["mat"]["game_look"]} if g["mat"].get("game_look") else {}),
            # (Blender's Z up is the game's Y: x, z, -y)
            "position": [round(ox, 4), round(oz, 4), round(-oy, 4)],
            "triangles": len(tris),
        })
    for old in os.listdir(out_dir):
        if old.endswith(".glb") and f"{LOOK_DIR}/{old}" not in {p["file"] for p in listed}:
            os.remove(os.path.join(out_dir, old))
    with open(os.path.join(out_dir, "pieces.json"), "w") as f:
        json.dump({"format": "flame.look-pieces/1", "cell": LOOK_CELL, "pieces": listed}, f, indent=1)
        f.write("\n")
    return listed
