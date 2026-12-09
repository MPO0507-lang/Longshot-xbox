"""What a map's make script builds a first layout with, in Blender (Z up, metres): materials, boxes and empties with
the custom properties the maps system reads (game/mods/campaign-maps/docs/map.md), and the save + export of the folder's map.blend and
map.glb. Only for first versions: a map is then edited in Blender and exported with game/mods/campaign-maps/tools/export_map.py."""

import math
import os

import bpy

from export_map import export


def begin():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def material(name, rgb):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*rgb, 1)
    return m


def box(name, at, size, mat=None, **props):
    bpy.ops.mesh.primitive_cube_add(size=1, location=at)
    ob = bpy.context.object
    ob.name = name
    ob.scale = size
    if mat:
        ob.data.materials.append(mat)
    for k, v in props.items():
        ob[k] = v
    return ob


def round_wall(name, at, radius, z0, z1, sides=None, **props):
    """An invisible wall round a round thing (a tower, a well, a pillar: a `cylinder` of `radius` at `at` = (x, y)): an
    octagon of two square boxes, the second turned 45 degrees, its sides `radius` from the middle. A square box round
    it holds Link off its sides at the corners, an invisible block (game/mods/campaign-maps/tools/check_solids.py finds them).
    `sides`: the cylinder's (build_kit.cylinder's `n`), its flats then `radius` cos(180/sides) from the middle, the
    octagon's sides on them. Returns the two boxes, named `name` and `name`45."""
    x, y = at
    if sides:
        radius *= math.cos(math.pi / sides)
    size = (2 * radius, 2 * radius, z1 - z0)
    a = box(name, (x, y, (z0 + z1) / 2), size, wall=1, **props)
    b = box(f"{name}45", (x, y, (z0 + z1) / 2), size, wall=1, **props)
    b.rotation_euler.z = math.radians(45)
    return a, b


def lava(name, lo, hi, **props):
    """Lava Link is burnt by, the game's lava floor (`HotStone`: stone, sub material Hot, as Dodongo's Cavern's): an invisible wall from corner `lo` to corner `hi` (x, y, z)
    with the game's lava preset, under the lava drawn (its top the lava's surface), out of the navmesh (the game's
    characters walk round it). Returns the wall."""
    at = tuple((a + b) / 2 for a, b in zip(lo, hi))
    size = tuple(abs(b - a) for a, b in zip(lo, hi))
    return box(name, at, size, wall=1, navmesh=0, presets="HotStone", **props)


def empty(name, at, turn=0.0, scale=None, params=None, rotate=None, place_name=None, links=None, **props):
    """An empty: a game actor placed by name (`actor=`), an arrival (`start=`)...; `scale` a uniform size for the actor;
    `params` its placement's parameters (its Dynamic), a Python float written `{value, type: "float"}` so it stays a
    float through the campaign's script (where 45.0 is 45); `place_name` its placement's name (AvoidTarget); `links`
    the other actors' empties it links to, by name (a Reference each)."""
    bpy.ops.object.empty_add(type="SINGLE_ARROW", location=at, rotation=(math.radians(-90), 0, math.radians(turn)))
    ob = bpy.context.object
    ob.name = name
    if scale is not None:
        ob.scale = (scale, scale, scale)
    if rotate is not None:
        # (the actor's whole rotation, degrees about the game's X, Y, Z, in place of the arrow's heading)
        ob["rotate"] = [float(a) for a in rotate]
    if params:
        ob["params"] = {k: ({"value": v, "type": "float"} if isinstance(v, float) else v) for k, v in params.items()}
    if place_name is not None:
        ob["place_name"] = place_name
    if links:
        ob["links"] = list(links)
    for k, v in props.items():
        ob[k] = v
    return ob


def prop(name, pid, at, turn=0.0, scale=None, **props):
    """The campaign's own prop `data/props/<pid>/` standing at `at`, turned `turn` degrees about up, sized `scale`
    (game/mods/campaign-maps/tools/props.py): an empty `prop = "<pid>"`; a `presence`, `lens` or `room` passed on to its meshes."""
    return empty(name, at, turn=turn, scale=scale, prop=pid, **props)


# (the game's turf kinds a turf area may name, as Foliage/ResTurfList/Default lists those Hyrule Field's scene has)
TURF_KINDS = ("Default", "Fresh", "FreshHalf")


def turf_area(name, at, size, turn=0.0, kind="Default"):
    """The game's field grass (its foliage turf, Hyrule Field's) over a rectangle of the map: a flat stand-in, green and
    see-through in Blender so the maker sees where the grass grows, `turf = "<kind>"` (TURF_KINDS). Only its place,
    size and turn are exported, as the map's turf areas (content.map's turf): the stand-in is never drawn nor solid,
    and nothing of it ships (the game lays its own blades on the solids under it, 2 m above `at` to 8 m below).
    `at` is Blender's (x, y, z) on the ground, `size` (width, depth) in metres, `turn` degrees about the up axis."""
    if kind not in TURF_KINDS:
        raise ValueError(f"{name}: turf is one of {', '.join(TURF_KINDS)}")
    stand_in = bpy.data.materials.get("turf-stand-in")
    if stand_in is None:
        stand_in = material("turf-stand-in", (0.25, 0.7, 0.2))
        bsdf = stand_in.node_tree.nodes["Principled BSDF"]
        bsdf.inputs["Alpha"].default_value = 0.35
        stand_in.diffuse_color = (0.25, 0.7, 0.2, 0.35)
        if hasattr(stand_in, "surface_render_method"):
            stand_in.surface_render_method = "BLENDED"
    bpy.ops.mesh.primitive_plane_add(size=1, location=at, rotation=(0, 0, math.radians(turn)))
    ob = bpy.context.object
    ob.name = name
    ob.scale = (size[0], size[1], 1)
    ob.data.materials.append(stand_in)
    ob.show_name = True
    ob.show_transparent = True
    ob["turf"] = kind
    return ob


def nav_area(name, points):
    """Walkable ground of the map's navmesh where it has no solid (a slope its look draws, a bridge, a ledge's top):
    a stand-in face through `points` (Blender's (x, y, z), three or more, in order round it), blue and see-through in
    Blender, `navmesh = 1`. Exported as data only (its triangles, game/mods/campaign-maps/tools/export_map.py): never drawn nor
    solid; the game makes the map's navmesh of its solids and these as the map loads."""
    if len(points) < 3:
        raise ValueError(f"{name}: a navmesh area is a face through three points or more")
    stand_in = bpy.data.materials.get("navmesh-stand-in")
    if stand_in is None:
        stand_in = material("navmesh-stand-in", (0.2, 0.45, 1.0))
        bsdf = stand_in.node_tree.nodes["Principled BSDF"]
        bsdf.inputs["Alpha"].default_value = 0.35
        stand_in.diffuse_color = (0.2, 0.45, 1.0, 0.35)
        if hasattr(stand_in, "surface_render_method"):
            stand_in.surface_render_method = "BLENDED"
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([tuple(p) for p in points], [], [list(range(len(points)))])
    mesh.materials.append(stand_in)
    ob = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(ob)
    ob.show_name = True
    ob.show_transparent = True
    ob["navmesh"] = 1
    return ob


def nav_out(*objects):
    """Walls or meshes of the look left out of the map's navmesh (`navmesh = 0`): still solid, the game's characters
    walk round them, not on them (a counter, the forge, a pool's edge). The objects, for chaining."""
    for ob in objects:
        ob["navmesh"] = 0
    return objects


def walk_path(name, points, closed=False):
    """A way the map's characters walk (an NPC's `path` or `by`, game/mods/campaign-npcs/docs/npc.md): one empty a point, in order,
    `walk = "<name>/<k>"`, the first `closed = 1` when it goes round. The campaign's maps have no navmesh to find a
    way on, so it is drawn here; `points` are Blender's (x, y, z), on the ground."""
    obs = []
    for k, p in enumerate(points):
        props = {"walk": f"{name}/{k}"}
        if closed and k == 0:
            props["closed"] = 1
        obs.append(empty(f"Walk_{name}_{k}", p, **props))
    return obs


# (the game's cliff pieces a natural edge is made of, by name, and their width at scale 1 in metres: measured from
# their models' bounds, the widest axis, which runs across their face)
CLIFFS = (("Land_DeathMtTrail_UmeCliff_A_01", 18.7), ("Land_DeathMtTrail_UmeCliff_A_02", 23.0))


def rock_edge(name, a, b, turn, scale=0.45, pieces=CLIFFS, overlap=0.8):
    """A natural wall from `a` to `b` (Blender x, y on the ground): the game's cliff pieces side by side, facing `turn`
    (the empty's: 0 north, 90 west, -90 east, 180 south), each `scale` of its size and overlapping its neighbour, turned
    a few degrees each so the face is not a straight line. The same each run: a fixed sequence, not a random one."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = math.hypot(dx, dy)
    at, k = 0.0, 0
    while at < length:
        actor, width = pieces[k % len(pieces)]
        w = width * scale
        t = min(at + w / 2, length) / length
        wobble = (-6, 4, -2, 7, -4)[k % 5]
        empty(f"{name}{k}", (a[0] + dx * t, a[1] + dy * t, 0), turn=turn + wobble, scale=scale, actor=actor, static=1)
        at += w * overlap
        k += 1


def room(name, presence, *objects):
    """A collection `name` of the scene there only while the campaign flag `presence` is set ("!Flag": while it is
    not): each mesh and wall put in it is a piece (game/mods/campaign-maps/docs/map.md, Pieces), drawn from its own file and shown as
    the flag changes, a solid one keeping Link out while it is there. `objects` moved into it (from wherever they
    were linked); more can be put in later with `put`. A whole dungeon in one file: a collection a room or a gate."""
    col = bpy.data.collections.new(name)
    bpy.context.scene.collection.children.link(col)
    col["presence"] = presence
    put(col, *objects)
    return col


def live_room(name, *objects, near=40, pivot=None, moves=False, when=None):
    """A room of the map (game/mods/campaign-maps/docs/map.md, Rooms): a collection `name` (letters and digits) whose meshes are
    drawn from their own file, room-<name>.glb, only while Link is within `near` metres (a dungeon's far rooms let go),
    and shown, moved and turned about `pivot` from code or by their animations. `pivot`: a location (Blender's axes)
    for a new empty <name>Pivot, which the room's objects are parented to (so it moves them in Blender too); its
    actions named "<name>.<Anim>" are the room's animations (`room_anim`). `moves`: its walls and meshes follow it
    (Link kept out where they are now); else they are the map's collision, fixed. `when`: {"<Flag>": "<Anim>"}, the
    animation played when the flag is set. `objects` moved into it; more with `put`. Returns the collection and the
    pivot (None without one)."""
    col = bpy.data.collections.new(name)
    bpy.context.scene.collection.children.link(col)
    col["room"] = name
    col["near"] = float(near)
    if moves:
        col["moves"] = 1
    if when:
        col["when"] = dict(when)
    put(col, *objects)
    pv = None
    if pivot is not None:
        pv = bpy.data.objects.new(f"{name}Pivot", None)
        pv.location = pivot
        col.objects.link(pv)
        col["pivot"] = pv.name
        bpy.context.view_layer.update()
        for ob in objects:
            ob.parent = pv
            ob.matrix_parent_inverse = pv.matrix_world.inverted()
    return col, pv


def room_anim(pivot, room, anim, keys, fps=24):
    """The room's animation `anim` (an action "<room>.<anim>" on its pivot): `keys` [(seconds, location, rotation),
    ...], each location and rotation (radians, XYZ Euler) the pivot's (Blender's axes; None: as it is). Left off the
    pivot afterwards (the room at rest; the exporter samples each action)."""
    ad = pivot.animation_data or pivot.animation_data_create()
    rest = (pivot.location.copy(), pivot.rotation_euler.copy())
    act = bpy.data.actions.new(f"{room}.{anim}")
    act.use_fake_user = True
    ad.action = act
    for t, loc, rot in keys:
        frame = 1 + round(t * fps)
        if loc is not None:
            pivot.location = loc
            pivot.keyframe_insert("location", frame=frame)
        if rot is not None:
            pivot.rotation_euler = rot
            pivot.keyframe_insert("rotation_euler", frame=frame)
    ad.action = None
    pivot.location, pivot.rotation_euler = rest
    return act


def scatter(name, actor, areas, count, seed=1, size_random=0.25, **props):
    """The game's actor `actor` scattered over `areas` by a Blender particle system (game/mods/campaign-maps/docs/map.md, Scatter):
    an emitter mesh `name` (`scatter = 1`: only scattered from, not drawn nor solid) of discs [(x, y, radius), ...] on
    the ground, its hair particles `count` (seeded: the same each export) instancing a template empty <name>Template
    with `actor` (and `props`: each placement's custom properties), each turned at random about up and sized
    from 1 down to 1 - size_random. Edit the count, the discs or paint a density in Blender: the exporter places what it shows.
    Returns the emitter."""
    import bmesh
    from mathutils import Matrix

    bm = bmesh.new()
    for x, y, r in areas:
        bmesh.ops.create_circle(bm, cap_ends=True, segments=16, radius=r, matrix=Matrix.Translation((x, y, 0.0)))
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    em = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(em)
    em["scatter"] = 1
    em.display_type = "WIRE"
    em.hide_render = True
    t = bpy.data.objects.new(f"{name}Template", None)
    t.empty_display_type = "SINGLE_ARROW"
    t.location = (0, 0, -10)
    bpy.context.scene.collection.objects.link(t)
    t["actor"] = actor
    for k, v in props.items():
        t[k] = v
    mod = em.modifiers.new("Scatter", "PARTICLE_SYSTEM")
    ps = mod.particle_system
    ps.seed = seed
    st = ps.settings
    st.type = "HAIR"
    st.count = count
    st.hair_length = 1.0
    st.emit_from = "FACE"
    st.use_emit_random = True
    st.distribution = "JIT"
    st.render_type = "OBJECT"
    st.instance_object = t
    st.particle_size = 1.0
    st.size_random = size_random
    # (each turned at random about up: the rotations of advanced hair, its x along up, spun about it)
    st.use_advanced_hair = True
    st.use_rotations = True
    st.rotation_mode = "GLOB_Z"
    st.phase_factor_random = 2.0
    return em


FRAMES_PER_HOUR = 10


def linear(hex_color):
    """#rrggbb (sRGB) as Blender's linear colour."""
    def lin(c):
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

    return tuple(lin(int(hex_color[1 + 2 * k : 3 + 2 * k], 16) / 255) for k in range(3))


def sun(keys):
    """The map's Sun and World (game/mods/campaign-maps/tools/export_map.py: the map's light through the day): each key (hour, elevation,
    azimuth, colour, strength, ambient, ambient strength) a keyframe at its hour (FRAMES_PER_HOUR frames an hour); one
    key, no keyframe: the same light all day."""
    from mathutils import Vector

    scn = bpy.context.scene
    scn["frames_per_hour"] = FRAMES_PER_HOUR
    data = bpy.data.lights.new("Sun", "SUN")
    ob = bpy.data.objects.new("Sun", data)
    scn.collection.objects.link(ob)
    world = scn.world or bpy.data.worlds.new("World")
    scn.world = world
    if world.node_tree is None and hasattr(world, "use_nodes"):
        world.use_nodes = True
    bg = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
    keyed = len(keys) > 1
    for hour, elevation, azimuth, color, strength, ambient, ambient_strength in keys:
        e, a = math.radians(elevation), math.radians(azimuth)
        # (toward the sun in the game's axes, then in Blender's: x, -z, y)
        g = (math.cos(e) * math.sin(a), math.sin(e), math.cos(e) * math.cos(a))
        ob.rotation_euler = Vector((0, 0, 1)).rotation_difference(Vector((g[0], -g[2], g[1]))).to_euler()
        data.color = linear(color)
        data.energy = strength
        bg.inputs["Color"].default_value = (*linear(ambient), 1)
        bg.inputs["Strength"].default_value = ambient_strength
        if keyed:
            f = round(hour * FRAMES_PER_HOUR)
            ob.keyframe_insert("rotation_euler", frame=f)
            data.keyframe_insert("color", frame=f)
            data.keyframe_insert("energy", frame=f)
            bg.inputs["Color"].keyframe_insert("default_value", frame=f)
            bg.inputs["Strength"].keyframe_insert("default_value", frame=f)
    return ob


def lamp(name, at, color, strength, reach, presence=None, hours=None):
    """A Point light: a lamp of the map (game/mods/campaign-maps/tools/export_map.py), its strength at 1 m (its Power, 4 pi times it) and the
    metres it reaches (its Custom Distance); with `presence`, lit only while that campaign flag says so; with `hours`
    (from, to), lit only then by the game's clock (`(18, 6)`: a lantern lit at dusk, out in the morning)."""
    data = bpy.data.lights.new(name, "POINT")
    data.color = linear(color)
    data.energy = strength * 4 * math.pi
    if hasattr(data, "use_custom_distance"):
        data.use_custom_distance = True
        data.cutoff_distance = reach
    ob = bpy.data.objects.new(name, data)
    ob.location = at
    if not hasattr(data, "use_custom_distance"):
        ob["range"] = reach
    if presence:
        ob["presence"] = presence
    if hours:
        ob["hours"] = f"{hours[0]:g}-{hours[1]:g}"
    bpy.context.scene.collection.objects.link(ob)
    return ob


BAKE = "Bake"


def bake_ao(objects=None, step=1.5, samples=32, distance=3.0, strength=0.65):
    """The light from everywhere that reaches each vertex baked into its colour (a colour attribute named Bake, which
    tools/export_map.py writes as the look's vertex colours and Longshot multiplies in: corners and the ground under a
    wall darker). `objects`: the look's meshes and pieces when left out. Each mesh's edges longer than `step` metres are
    cut first, so the shade has vertices to lie on (a big box is 8 corners); `distance` how far an occluder counts;
    `strength` how dark a corner that sees nothing gets (0 none, 1 black)."""
    import bmesh

    from export_map import _meshes

    scn = bpy.context.scene
    obs = list(objects) if objects is not None else _meshes(scn)
    for ob in obs:
        bm = bmesh.new()
        bm.from_mesh(ob.data)
        for _ in range(6):
            sx, sy, sz = ob.matrix_world.to_scale()
            long = [e for e in bm.edges if ((e.verts[0].co - e.verts[1].co) * ob.matrix_world.to_scale()).length > step]
            if not long:
                break
            bmesh.ops.subdivide_edges(bm, edges=long, cuts=1, use_grid_fill=True)
        bm.to_mesh(ob.data)
        bm.free()
        attrs = ob.data.color_attributes
        if BAKE in attrs:
            attrs.remove(attrs[BAKE])
        attrs.active_color = attrs.new(BAKE, "BYTE_COLOR", "POINT")
    scn.render.engine = "CYCLES"
    scn.cycles.samples = samples
    scn.cycles.device = "CPU"
    if scn.world is None:
        scn.world = bpy.data.worlds.new("World")
    scn.world.light_settings.distance = distance
    bpy.ops.object.select_all(action="DESELECT")
    for ob in obs:
        ob.select_set(True)
    bpy.context.view_layer.objects.active = obs[0]
    bpy.ops.object.bake(type="AO", target="VERTEX_COLORS")
    bpy.ops.object.select_all(action="DESELECT")
    # (softened: a corner that sees nothing 1 - strength, not black)
    for ob in obs:
        a = ob.data.color_attributes[BAKE]
        for d in a.data:
            v = 1.0 - strength * (1.0 - d.color[0])
            d.color = (v, v, v, 1.0)
    return obs


def put(col, *objects):
    """`objects` moved into the collection `col` (out of the others they were in)."""
    for ob in objects:
        for other in list(ob.users_collection):
            other.objects.unlink(ob)
        col.objects.link(ob)
    return col


def finish(folder):
    """map.blend (unpacked: mod check refuses a zstd frame outside romfs/) and map.glb in `folder`."""
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(folder, "map.blend"), compress=False)
    for old in ("map.blend1",):
        p = os.path.join(folder, old)
        if os.path.exists(p):
            os.remove(p)
    print(export(folder))
