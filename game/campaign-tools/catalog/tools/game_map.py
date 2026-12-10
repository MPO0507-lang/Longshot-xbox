"""A game map changed in Blender, its changes alone kept: a campaign's edit of one of the game's maps.

`edit(map, edit_id)` opens a working file of the game map `map` (`KakarikoVillage_Child`, a map the catalog wrote with
`mod catalog --maps` or `--all-maps`): each of its placements an empty in the game's place, turn and size, showing its
actor's model (linked from the catalog's game/Actors.blend), with the campaign's edit `data/mapedits/<edit_id>/`
applied when it has one. Move, turn, size or delete the empties, or add one (an empty with `actor = "<Actor>"`, or an
actor dragged from the "Longshot game" library, made a placement by `place`), then `export()` writes **only the
changes** to `data/mapedits/<edit_id>/mapedit.json` (`flame.mapedit/1`: the maps submod's docs/mapedit.md): a
placement patch of Longshot's (its docs/modding/files.md, "Placements in a map") a layer, each placement named by its
`Hash`: `remove` a deleted one, `set` its `Translate`, `Rotate`, `Scale` or `Gyaml` changed, `add` a new one (its hash
made of the campaign's id, the edit's and the object's name, so the same object keeps it). Nothing of the game's map is
in it but the hashes and names it changes; the game's terrain, collision and baked light stay the game's.

The working file holds the game's placements: it is the catalog's (`<catalog>/edits/<edit_id>.blend`), never the
repository's. It can be thrown away at any time: `edit` makes it again from the catalog and the edit.

Run in Blender (Python console, or headless):
  import sys; sys.path.insert(0, "<Longshot>/game/campaign-tools/catalog/tools"); import game_map
  game_map.edit("KakarikoVillage_Child", "kakariko-market")   # opens the working file
  ... (move, delete, add) ...
  game_map.export()                                            # data/mapedits/kakariko-market/mapedit.json
"""

import json
import math
import os
import sys

import bpy
from mathutils import Euler, Matrix, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)
import catalog  # noqa: E402

FORMAT = "flame.mapedit/1"
LAYERS = ("static", "dynamic")
# (the game's space (Y up) as Blender's (Z up), as catalog_build's game/Maps.blend places them: x, -z, y)
GAME_TO_BLENDER = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))
BLENDER_TO_GAME = GAME_TO_BLENDER.inverted()
# (what counts as unchanged: a placement's numbers as the file keeps them, and Blender's floats)
EPS = 1e-4
DIGITS = 5
# (an edit's id, as the campaign's data ids are)
ID_CHARS = set("abcdefghijklmnopqrstuvwxyz0123456789-")


def _campaign(start):
    """The campaign's folder: the outermost one with a mod.toml and a data/ above `start`."""
    found, d = None, os.path.abspath(start)
    while True:
        if os.path.isfile(os.path.join(d, "mod.toml")) and os.path.isdir(os.path.join(d, "data")):
            found = d
        up = os.path.dirname(d)
        if up == d:
            return found
        d = up


def _fnv64(text):
    h = 0xCBF29CE484222325
    for b in text.encode("utf-8"):
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def _hex(h):
    return f"0x{h:016x}"


def placement_matrix(p):
    """A placement's matrix in Blender's space: the game's translate, rotate (radians, X then Y then Z) and scale."""
    t = Matrix.Translation(Vector(p["position"]))
    r = Euler(p["rotate"], "XYZ").to_matrix().to_4x4()
    s = Matrix.Diagonal((*p["scale"], 1.0))
    return GAME_TO_BLENDER @ t @ r @ s @ BLENDER_TO_GAME


def game_srt(matrix, like=None):
    """An object's matrix as the game's translate, rotate and scale (lists, rounded); `like` the rotate to stay near."""
    m = BLENDER_TO_GAME @ matrix @ GAME_TO_BLENDER
    t, q, s = m.decompose()
    e = q.to_euler("XYZ", Euler(like, "XYZ")) if like else q.to_euler("XYZ")
    r = lambda v: [round(float(x), DIGITS) + 0.0 for x in v]  # noqa: E731  (+0.0: never -0.0)
    return r(t), r(e), r(s)


def _same_matrix(a, b):
    return all(abs(a[i][j] - b[i][j]) < EPS for i in range(4) for j in range(4))


def _paths(edit_id, folder, repo):
    if not edit_id or set(edit_id) - ID_CHARS or not edit_id[0].isalpha():
        raise ValueError(f'"{edit_id}": an edit\'s id is lower case words with - (kakariko-market)')
    data = os.path.join(repo, "data", "mapedits", edit_id, "mapedit.json")
    work = os.path.join(folder, "edits", f"{edit_id}.blend")
    return data, work


def _game_map(folder, name):
    index = catalog._index(folder)
    entry = (index.get("maps") or {}).get(name)
    if not entry:
        raise ValueError(f"{name}: not in the catalog (Longshot.exe mod catalog --maps {name}, or --all-maps)")
    with open(os.path.join(folder, entry["file"]), encoding="utf-8") as f:
        doc = json.load(f)
    placements = {}
    for p in doc["placements"]:
        if not p.get("hash"):
            raise ValueError(f"{name}: written by an older mod catalog (no hash): run it again for this map")
        placements[p["hash"]] = p
    return placements


def read_edit(path):
    """An edit's file read (none: an empty one)."""
    if not os.path.isfile(path):
        return None
    with open(path, encoding="utf-8") as f:
        doc = json.load(f)
    if doc.get("format") != FORMAT:
        raise ValueError(f'{path}: wants "format": "{FORMAT}"')
    return doc


def _empty(scene, col, actor, hash_, layer, matrix, actors):
    em = bpy.data.objects.new(f"{actor}#{hash_[2:]}", None)
    em.empty_display_type = "PLAIN_AXES"
    em.empty_display_size = 0.3
    em["actor"] = actor
    em["game_hash"] = hash_
    em["game_layer"] = layer
    if actor in actors:
        em.instance_type = "COLLECTION"
        em.instance_collection = actors[actor]
    col.objects.link(em)
    em.matrix_world = matrix
    return em


def _actors(folder, names):
    """The catalog's Actors.blend collections of `names`, linked (the models only shown: the edit file is the catalog's)."""
    path = os.path.join(folder, "game", "Actors.blend")
    if not os.path.isfile(path):
        return {}
    have = {c.name: c for c in bpy.data.collections if c.library and c.name in names}
    want = [n for n in names if n not in have]
    if want:
        with bpy.data.libraries.load(path, link=True, relative=False) as (src, dst):
            dst.collections = [c for c in src.collections if c in set(want)]
        have.update({c.name: c for c in dst.collections if c is not None})
    return have


def edit(map_name, edit_id, repo=None, folder=None, save=True):
    """The working file of `edit_id` (a change of the game map `map_name`): made anew from the catalog and the edit's
    file, saved in the catalog (`<catalog>/edits/<edit_id>.blend`). How many placements, and the edit's ops applied."""
    repo = repo or _campaign(os.getcwd()) or _campaign(HERE)
    if not repo:
        raise ValueError("no campaign found: run Blender from the campaign's folder (the one with mod.toml and data/), "
                         "or pass repo=\"<the campaign's folder>\"")
    folder = folder or catalog.find(repo)
    if not folder:
        raise ValueError("no catalog (Longshot.exe mod catalog writes it; LONGSHOT_CATALOG names its folder)")
    data_path, work = _paths(edit_id, folder, repo)
    doc = read_edit(data_path)
    if doc and doc.get("map") != map_name:
        raise ValueError(f"{data_path}: edits {doc.get('map')}, not {map_name}")
    game = _game_map(folder, map_name)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene["game_map"] = map_name
    scene["game_map_edit"] = edit_id
    scene["game_map_repo"] = repo
    col = bpy.data.collections.new(map_name)
    scene.collection.children.link(col)
    ops = {layer: (doc or {}).get(layer, []) for layer in LAYERS}
    added = [o for layer in LAYERS for o in ops[layer] if o["op"] == "add"]
    actors = _actors(folder, {p["actor"] for p in game.values()} | {o["value"]["Gyaml"] for o in added})
    removed = {o["hash"] for layer in LAYERS for o in ops[layer] if o["op"] == "remove"}
    sets = {}
    for layer in LAYERS:
        for o in ops[layer]:
            if o["op"] == "set":
                sets.setdefault(o["hash"], {})[o["path"]] = o["value"]
    n = 0
    for h, p in game.items():
        if h in removed:
            continue
        q = dict(p)
        s = sets.get(h, {})
        q["position"] = s.get("Translate", p["position"])
        q["rotate"] = s.get("Rotate", p["rotate"])
        q["scale"] = s.get("Scale", p["scale"])
        _empty(scene, col, s.get("Gyaml", p["actor"]), h, p["layer"], placement_matrix(q), actors)
        n += 1
    for layer in LAYERS:
        for o in ops[layer]:
            if o["op"] != "add":
                continue
            v = o["value"]
            p = {"position": v.get("Translate", [0, 0, 0]), "rotate": v.get("Rotate", [0, 0, 0]),
                 "scale": v.get("Scale", [1, 1, 1])}
            em = _empty(scene, col, v["Gyaml"], o["hash"], layer, placement_matrix(p), actors)
            if "x-name" in o:
                em.name = o["x-name"]
            n += 1
    if save:
        os.makedirs(os.path.dirname(work), exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=work, compress=False, relative_remap=False)
    print(f"game_map: {map_name}, {n} placements, the edit {edit_id} applied ({len(added)} added, {len(removed)} "
          f"removed, {len(sets)} changed): {work}")
    return n


def place(ob, layer="dynamic"):
    """An object made a new placement of the map: its actor from its `actor` or the game collection it instances."""
    actor = ob.get("actor")
    if not actor and ob.instance_type == "COLLECTION" and ob.instance_collection is not None:
        actor = ob.instance_collection.name
    if not actor:
        raise ValueError(f"{ob.name}: no actor (an empty with actor = \"<Actor>\", or a game actor dragged in)")
    ob["actor"] = actor
    ob["game_layer"] = layer
    return ob


def changes(scene=None, folder=None):
    """The scene's changes to its game map, as `{"static": [ops], "dynamic": [ops]}`, each list sorted (removes, sets,
    adds; by hash): byte for byte the same for the same scene. A new placement's hash is given to its object."""
    scene = scene or bpy.context.scene
    map_name, edit_id = scene.get("game_map"), scene.get("game_map_edit")
    if not map_name or not edit_id:
        raise ValueError("not a game map's working file (game_map.edit makes one)")
    repo = scene.get("game_map_repo") or _campaign(os.getcwd())
    if not repo:
        raise ValueError("no campaign found for this working file (game_map.edit makes it again)")
    folder = folder or catalog.find(repo)
    if not folder:
        raise ValueError("no catalog (Longshot.exe mod catalog writes it; LONGSHOT_CATALOG names its folder)")
    game = _game_map(folder, map_name)
    # (the objects' world matrices as they stand now: a script's moves are applied at the next update)
    bpy.context.view_layer.update()
    campaign_id = catalog._mod_id(repo) or "campaign"
    out = {layer: [] for layer in LAYERS}
    seen = set()
    for ob in scene.objects:
        if catalog.MARK in ob.keys() or "actor" not in ob.keys():
            continue
        actor = str(ob["actor"])
        h = ob.get("game_hash")
        if h in game and h not in seen:
            seen.add(h)
            p = game[h]
            layer = p["layer"]
            if not _same_matrix(ob.matrix_world, placement_matrix(p)):
                t, r, s = game_srt(ob.matrix_world, p["rotate"])
                for path, now, was in (("Translate", t, p["position"]), ("Rotate", r, p["rotate"]),
                                       ("Scale", s, p["scale"])):
                    if any(abs(a - b) > EPS for a, b in zip(now, was)):
                        out[layer].append({"op": "set", "hash": h, "path": path, "value": now})
            if actor != p["actor"]:
                out[layer].append({"op": "set", "hash": h, "path": "Gyaml", "value": actor})
            continue
        # (a new placement: its hash made of the campaign's id, the edit's and its object's name)
        layer = str(ob.get("game_layer", "dynamic"))
        if layer not in LAYERS:
            raise ValueError(f'{ob.name}: game_layer = "{layer}" (static or dynamic)')
        h = _hex(_fnv64(f"{campaign_id}:{edit_id}:{ob.name}"))
        if h in game or h in seen:
            raise ValueError(f"{ob.name}: its hash {h} is taken: rename it")
        seen.add(h)
        ob["game_hash"] = h
        t, r, s = game_srt(ob.matrix_world)
        out[layer].append({"op": "add", "hash": h, "x-name": ob.name,
                           "value": {"Gyaml": actor, "Translate": t, "Rotate": r, "Scale": s}})
    for h, p in game.items():
        if h not in seen:
            out[p["layer"]].append({"op": "remove", "hash": h})
    order = {"remove": 0, "set": 1, "add": 2}
    paths = {"Gyaml": 0, "Translate": 1, "Rotate": 2, "Scale": 3}
    for layer in LAYERS:
        out[layer].sort(key=lambda o: (order[o["op"]], o["hash"], paths.get(o.get("path"), 9)))
    return out


def export(scene=None, folder=None):
    """`changes` written to the edit's data/mapedits/<id>/mapedit.json: its path, and how many ops."""
    scene = scene or bpy.context.scene
    ops = changes(scene, folder)
    repo = scene.get("game_map_repo") or _campaign(os.getcwd())
    # (the id is the scene's own property, which a hand may have changed: checked again, so the file written is always
    # data/mapedits/<id>/mapedit.json of the campaign)
    path, _work = _paths(scene["game_map_edit"], "", repo)
    doc = {"format": FORMAT, "id": scene["game_map_edit"], "map": scene["game_map"], **ops}
    os.makedirs(os.path.dirname(path), exist_ok=True)
    text = json.dumps(doc, indent=2, ensure_ascii=False) + "\n"
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    n = sum(len(v) for v in ops.values())
    print(f"game_map: {path}: {n} changes")
    return path, n
