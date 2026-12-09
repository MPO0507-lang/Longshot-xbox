"""A campaign item's look made for the game's own model (an item's `model` in item.json: the game draws it lying in a
map, in hand, held up in the item-get and in the pause menu, in the material of the game model it is put in), from the
Blender scene an item's make.py has just built. Called at the end of that make.py:

    sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "mods", "items", "tools")); import game_model
    game_model.export(coll, HERE, "ember")

It writes <name>-game.glb and its textures beside it:
- <name>-game.png: one atlas for every material of the scene, a patch each: a material's image (its UVs brought into
  the patch) or its base colour (a glowing one lighter, as the game's material has no light of its own).
- <name>-game-nrm/-rgh/-mtl/-ao.png: the material's other maps, the item's own: flat normals, each patch's roughness
  and metal, no baked shadow (the game's material's own are its texture's, not the item's).
A see-through material (a glow's or a flame's sheet, `BLENDED`) is left out: the game draws a sheet solid.

The game's model is Zelda's Letter's (DONOR): a still item whose plain material costs nothing (the Zora's Sapphire's
gem material cost ~70 ms a frame, 2026-12-08). Its middle (its box's centre) is put at HELD, the place of the
letter's Back bone, the bone it is drawn on: the game turns it about its middle (the item-get, the menu), held high.
item.json then names, for the tier:

    "model": { "gltf": "<name>-game.glb", "from": "Item_ZeldaLetter", "wears": "Mt_Item_ZeldaLetter_Alb",
               "skin": { "Mt_Item_ZeldaLetter_Alb": "<name>-game.png", "Mt_Item_ZeldaLetter_Nrm": "<name>-game-nrm.png",
                         "Mt_Item_ZeldaLetter_Rgh": "<name>-game-rgh.png", "Mt_Item_ZeldaLetter_Mtl": "<name>-game-mtl.png",
                         "Mt_Item_ZeldaLetter_AO": "<name>-game-ao.png" } }
"""

import math
import os

import bmesh
import bpy
import numpy as np

DONOR = "Item_ZeldaLetter"
# (the letter's Back bone: Skl_Root 0.11 m over the model's origin, Back 0.109 m over it; Blender's x, y, z, so the
# glb's (x, z, -y))
HELD = (0.0, 0.0, 0.219)
# (each material's patch in the atlas, pixels; a UV kept this far inside it, so no neighbour bleeds in)
PATCH = 128
INSET = 3


def _save(path, rgba):
    """A PNG of `rgba` (rows from the bottom, as Blender's images are)."""
    h, w = rgba.shape[:2]
    img = bpy.data.images.new(os.path.splitext(os.path.basename(path))[0], w, h, alpha=True)
    img.pixels[:] = np.clip(rgba, 0, 1).astype(np.float32).ravel()
    img.filepath_raw = path
    img.file_format = "PNG"
    img.save()
    return img


def _look(m):
    """A material's image (or None), base colour, roughness, metal, glow and whether it is see-through."""
    p = m.node_tree.nodes.get("Principled BSDF") if m and m.use_nodes else None
    if p is None:
        return None, (0.8, 0.8, 0.8), 0.5, 0.0, 0.0, False
    links = p.inputs["Base Color"].links
    img = links[0].from_node.image if links and links[0].from_node.type == "TEX_IMAGE" else None
    glow = p.inputs["Emission Strength"].default_value if "Emission Strength" in p.inputs else 0.0
    blend = getattr(m, "surface_render_method", "") == "BLENDED" or getattr(m, "blend_method", "") == "BLEND"
    return (img, tuple(p.inputs["Base Color"].default_value[:3]), p.inputs["Roughness"].default_value,
            p.inputs["Metallic"].default_value, glow, blend)


def _pixels(img, n):
    """An image resampled to n x n (nearest), RGBA, rows from the bottom."""
    w, h = img.size
    a = np.array(img.pixels[:], np.float32).reshape(h, w, 4)
    ys = (np.arange(n) * h // n).clip(0, h - 1)
    xs = (np.arange(n) * w // n).clip(0, w - 1)
    return a[ys][:, xs]


def export(coll, here, name):
    """<name>-game.glb and its textures from the meshes of `coll` (see above). The scene is changed: run it last."""
    objs = [o for o in coll.objects if o.type == "MESH"]
    for o in list(coll.objects):
        if o not in objs:
            bpy.data.objects.remove(o)
    looks = {}
    for o in objs:
        for m in o.data.materials:
            if m is not None and m.name not in looks:
                looks[m.name] = _look(m)
    # (a see-through sheet's faces out, and an object left with none)
    for o in list(objs):
        bm = bmesh.new()
        bm.from_mesh(o.data)
        mats = o.data.materials
        gone = [f for f in bm.faces if f.material_index < len(mats) and mats[f.material_index] is not None
                and looks[mats[f.material_index].name][5]]
        bmesh.ops.delete(bm, geom=gone, context="FACES")
        bm.to_mesh(o.data)
        bm.free()
        if not o.data.polygons:
            objs.remove(o)
            bpy.data.objects.remove(o)
    kept = [k for k, v in looks.items() if not v[5]]
    g = max(1, math.ceil(math.sqrt(len(kept))))
    size = g * PATCH
    patch = {k: (i % g, i // g) for i, k in enumerate(kept)}
    # (each image material's UV box over all its faces: UVs past 0..1, a tiling texture, brought into one copy)
    box = {}
    for o in objs:
        uv = o.data.uv_layers.active.data if o.data.uv_layers else None
        for f in o.data.polygons:
            m = o.data.materials[f.material_index] if f.material_index < len(o.data.materials) else None
            if uv is None or m is None or looks[m.name][0] is None:
                continue
            for li in f.loop_indices:
                u, v = uv[li].uv
                lo, hi = box.get(m.name, ((u, v), (u, v)))
                box[m.name] = ((min(lo[0], u), min(lo[1], v)), (max(hi[0], u), max(hi[1], v)))
    alb = np.zeros((size, size, 4), np.float32)
    alb[..., 3] = 1
    rgh = np.ones((size, size, 4), np.float32)
    mtl = np.zeros((size, size, 4), np.float32)
    mtl[..., 3] = 1
    for k in kept:
        img, rgb, rough, metal, glow, _ = looks[k]
        px, py = patch[k]
        ys, xs = slice(py * PATCH, (py + 1) * PATCH), slice(px * PATCH, (px + 1) * PATCH)
        lift = min(glow, 1.0) * 0.35
        if img is not None and img.size[0] > 0:
            p = _pixels(img, PATCH)
            alb[ys, xs, :3] = p[..., :3] * (1 - lift) + lift
        else:
            alb[ys, xs, :3] = np.array(rgb) * (1 - lift) + lift
        rgh[ys, xs, :3] = rough
        mtl[ys, xs, :3] = metal
    paths = {s: os.path.join(here, f"{name}-game{s}.png") for s in ("", "-nrm", "-rgh", "-mtl", "-ao")}
    atlas = _save(paths[""], alb)
    flat = lambda rgb: np.concatenate([np.full((16, 16, 3), rgb, np.float32), np.ones((16, 16, 1), np.float32)], -1)
    _save(paths["-nrm"], flat((0.5, 0.5, 1.0)))
    _save(paths["-rgh"], rgh)
    _save(paths["-mtl"], mtl)
    _save(paths["-ao"], flat((1.0, 1.0, 1.0)))
    # (every face's UVs in its material's patch: an image's brought in from its box, a colour's at the patch's middle)
    game = bpy.data.materials.new(f"{name}-game")
    game.use_nodes = True
    t = game.node_tree.nodes.new("ShaderNodeTexImage")
    t.image = atlas
    game.node_tree.links.new(t.outputs["Color"], game.node_tree.nodes["Principled BSDF"].inputs["Base Color"])
    span = (PATCH - 2 * INSET) / size
    for o in objs:
        me = o.data
        if not me.uv_layers:
            me.uv_layers.new(name="UVMap")
        uv = me.uv_layers.active.data
        for f in me.polygons:
            m = me.materials[f.material_index] if f.material_index < len(me.materials) else None
            px, py = patch.get(m.name if m else "", (0, 0))
            x0, y0 = (px * PATCH + INSET) / size, (py * PATCH + INSET) / size
            b = box.get(m.name) if m else None
            for li in f.loop_indices:
                if b is None:
                    uv[li].uv = (x0 + span / 2, y0 + span / 2)
                    continue
                (lu, lv), (hu, hv) = b
                u = (uv[li].uv[0] - lu) / (hu - lu) if hu > lu else 0.5
                v = (uv[li].uv[1] - lv) / (hv - lv) if hv > lv else 0.5
                if lu >= 0 and lv >= 0 and hu <= 1 and hv <= 1:
                    u, v = uv[li].uv
                uv[li].uv = (x0 + u * span, y0 + v * span)
        me.materials.clear()
        me.materials.append(game)
    # (its middle at HELD)
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    lo = [min(v.co[k] for o in objs for v in o.data.vertices) for k in range(3)]
    hi = [max(v.co[k] for o in objs for v in o.data.vertices) for k in range(3)]
    for o in objs:
        o.location = tuple(HELD[k] - (lo[k] + hi[k]) / 2 for k in range(3))
    bpy.ops.object.transform_apply(location=True, rotation=False, scale=False)
    out = os.path.join(here, f"{name}-game.glb")
    bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", use_selection=True, export_yup=True,
                              export_apply=True, export_materials="EXPORT", export_animations=False,
                              export_image_format="AUTO")
    print("wrote", os.path.normpath(out))
    return out
