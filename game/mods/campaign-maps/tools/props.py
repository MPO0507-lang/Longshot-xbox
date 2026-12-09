"""The campaign's own props (decorations and objects made in Blender: `data/props/<id>/`, game/mods/campaign-maps/docs/props.md)
placed in a map by an empty `prop = "<id>"`.

A prop is the campaign's own, like its items: `data/props/<id>/make.py` builds it in Blender (`prop.blend`, its source)
and writes `prop.glb` (its look: meshes in metres, Z up in Blender, standing on its origin, facing -Y) and `prop.json`
(how it holds Link: `"solid": true` each mesh solid as its bounds (the default), `false` it only draws, or `"walls"`:
boxes `{"at": [x, y, z], "size": [x, y, z]}` in the prop's own space (Blender's, metres) in place of its meshes'
bounds). Its materials may wear the game's textures by name (build_kit.game_material: `game_texture`), never a picture
of the game's.

A map exports each placement's meshes into its own files as if they were drawn in it (`place`, from export_map): in
look.glb (or a piece's or a room's file, by the empty's presence, lens or room), and its solids in map.glb; the empty
itself is no node of the map. In Blender, `show` draws each placement's prop under its empty while you work (with the
catalog submod's show, through game/mods/campaign-maps/tools/catalog_preview.py: never saved nor exported).
"""

import json
import math
import os

import bpy
from mathutils import Matrix, Vector

# (the mark of what is made for an export or a preview, taken away after: catalog.py's own, so a save or an export
# takes a preview away with the catalog's)
MARK = "catalog"
# (an export's made objects: left out of nothing (they are the map's own look), taken away after it)
MADE = "prop_made"
# (an empty's -90 degree x turn (map_kit.empty: its arrow along the heading) undone: the prop stands up)
UPRIGHT = Matrix.Rotation(math.radians(90), 4, "X")
# (what an empty passes on to its prop's meshes: which file draws them)
PASSED = ("presence", "lens", "room", "navmesh")


def root(start):
    """The campaign folder holding `data/props` above `start` (a map's folder), else above the open .blend file, else
    the campaign these tools are in; or None."""
    for s in (start, os.path.dirname(bpy.data.filepath) if bpy.data.filepath else None, os.path.dirname(__file__)):
        if not s:
            continue
        d = os.path.abspath(s)
        while True:
            if os.path.isdir(os.path.join(d, "data", "props")):
                return d
            up = os.path.dirname(d)
            if up == d:
                break
            d = up
    return None


def placements(scene):
    """The scene's prop empties."""
    return [ob for ob in scene.objects if ob.type == "EMPTY" and "prop" in ob.keys() and MARK not in ob.keys()]


def read(folder, pid):
    """A prop's data (prop.json) and its glb's path; raises when it has none."""
    base = os.path.join(folder, "data", "props", str(pid))
    glb = os.path.join(base, "prop.glb")
    if not os.path.isfile(glb):
        raise ValueError(f'prop = "{pid}": no data/props/{pid}/prop.glb (its make.py writes it)')
    data = {}
    path = os.path.join(base, "prop.json")
    if os.path.isfile(path):
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
    return data, glb


def _import(glb):
    """The glb's objects imported (their data-blocks new): the objects, and every new data-block."""
    before = set(bpy.data.objects)
    had = {k: set(getattr(bpy.data, k)) for k in ("meshes", "materials", "images")}
    bpy.ops.import_scene.gltf(filepath=glb)
    new = [o for o in bpy.data.objects if o not in before]
    blocks = [d for k, was in had.items() for d in getattr(bpy.data, k) if d not in was]
    for o in new:
        for c in list(o.users_collection):
            c.objects.unlink(o)
    return new, blocks


def _box(name, at, size, matrix):
    me = bpy.data.meshes.new(name)
    hx, hy, hz = (s / 2 for s in size)
    vs = [(x, y, z) for z in (-hz, hz) for y in (-hy, hy) for x in (-hx, hx)]
    me.from_pydata(vs, [], [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)])
    ob = bpy.data.objects.new(name, me)
    ob.matrix_world = matrix @ Matrix.Translation(Vector(at))
    ob["wall"] = 1
    return ob, me


def place(scene, asset_dir):
    """For an export: each prop empty's meshes (and walls) made in the scene where it stands, and the empty marked out
    of the map. What to take away after: (made objects, made data-blocks, marked empties)."""
    from export_map import PREVIEW

    obs, blocks, marked = [], [], []
    ems = placements(scene)
    if not ems:
        return obs, blocks, marked
    folder = root(asset_dir)
    if folder is None:
        raise ValueError(f"{ems[0].name}: prop = ... but no data/props above {asset_dir}")
    loaded = {}
    for em in ems:
        pid = str(em["prop"])
        if pid not in loaded:
            data, glb = read(folder, pid)
            new, made = _import(glb)
            blocks += made
            loaded[pid] = (data, [o for o in new if o.type == "MESH"])
            # (the imported originals only templates: copied below)
            for o in new:
                obs.append(o)
        data, meshes = loaded[pid]
        m = em.matrix_world @ UPRIGHT
        walls = data.get("walls") or []
        solid = data.get("solid", True) and not walls
        for k, src in enumerate(meshes):
            ob = bpy.data.objects.new(f"{em.name}.{src.name}", src.data)
            ob.matrix_world = m @ src.matrix_world
            if not solid:
                ob["solid"] = 0
            for key in PASSED:
                if key in em.keys():
                    ob[key] = em[key]
            ob[MADE] = 1
            scene.collection.objects.link(ob)
            obs.append(ob)
        for k, w in enumerate(walls):
            ob, me = _box(f"{em.name}.wall{k}", w["at"], w["size"], m)
            for key in ("presence", "lens", "room"):
                if key in em.keys():
                    ob[key] = em[key]
            ob[MADE] = 1
            scene.collection.objects.link(ob)
            obs.append(ob)
            blocks.append(me)
        if PREVIEW not in em.keys():
            em[PREVIEW] = 1
            marked.append(em)
    return obs, blocks, marked


def take_away(obs, blocks, marked):
    """What `place` made taken away again, and its empties' marks."""
    from export_map import PREVIEW

    for ob in obs:
        if ob.name in bpy.data.objects:
            bpy.data.objects.remove(ob, do_unlink=True)
    kinds = ((bpy.types.Mesh, bpy.data.meshes), (bpy.types.Material, bpy.data.materials), (bpy.types.Image, bpy.data.images))
    for d in blocks:
        for t, block in kinds:
            if isinstance(d, t) and d.name in block and block[d.name] == d:
                block.remove(d)
                break
    for em in marked:
        if PREVIEW in em.keys():
            del em[PREVIEW]


def show(scene, col):
    """A preview: each prop empty's prop drawn under it (in the catalog's hidden collection `col`, marked: a save and an
    export take it away). How many."""
    shown = 0
    ems = placements(scene)
    if not ems:
        return 0
    start = os.path.dirname(bpy.data.filepath) if bpy.data.filepath else os.getcwd()
    folder = root(start)
    if folder is None:
        return 0
    models = {}
    for em in ems:
        pid = str(em["prop"])
        if pid not in models:
            name = f"__catalog__:prop:{pid}"
            mc = bpy.data.collections.get(name)
            if mc is None:
                try:
                    _, glb = read(folder, pid)
                except ValueError as e:
                    print(f"props: {e}")
                    models[pid] = None
                    continue
                new, made = _import(glb)
                for d in made:
                    d[MARK] = 1
                mc = bpy.data.collections.new(name)
                mc[MARK] = 1
                for o in new:
                    o[MARK] = 1
                    o.hide_select = True
                    mc.objects.link(o)
                col.children.link(mc)
                for lc in bpy.context.view_layer.layer_collection.children:
                    if lc.collection == col:
                        for k in lc.children:
                            if k.collection == mc:
                                k.exclude = True
            models[pid] = mc
        mc = models[pid]
        if mc is None:
            continue
        # (an empty dragged in from the campaign library (campaign/Props.blend) shows its prop by an appended copy:
        # let go of it, so the map's file never keeps a copy and the preview is always the repository's prop.glb)
        if em.instance_type == "COLLECTION" and em.instance_collection is not None and "prop" in em.instance_collection.keys():
            em.instance_collection = None
            em.instance_type = "NONE"
        inst = bpy.data.objects.new(f"__catalog__:{em.name}", None)
        inst.instance_type = "COLLECTION"
        inst.instance_collection = mc
        inst[MARK] = 1
        inst.hide_select = True
        col.objects.link(inst)
        inst.parent = em
        inst.matrix_parent_inverse = Matrix.Identity(4)
        inst.matrix_basis = UPRIGHT
        shown += 1
    return shown
