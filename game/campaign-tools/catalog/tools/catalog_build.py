"""The catalog's Blender asset libraries, made from what `Longshot.exe mod catalog` wrote (its index.json, game/models,
game/textures): Blender only treats .blend files as an asset library, so this makes them, in the catalog's folder
(never in the repository: the catalog is your own game's, never committed or shipped).

  game/Actors.blend      one asset collection per game actor (its model, its textures beside it): drag it into a map
  game/Materials.blend   one asset material per game texture set, `game:<Tex>` (its colour, its normal rebuilt from the
                         game's two-channel map, its roughness): for a mesh of your own
  game/Maps.blend        one asset collection per whole game map `mod catalog --maps` read (game/maps/<Map>.json):
                         each placement an instance of its actor's collection, linked from Actors.blend (the file
                         holds no mesh): drag it into a map as an overlay to lay it out against
  game/blender_assets.cats.txt  its asset catalogs: Game/Actors/<Land|Obj|Npc|Enemy|Item|Other>, Game/Materials,
                         Game/Maps (the library "Longshot game": game/, linked)

and the campaign's own, from this repository's data (the library "Longshot campaign": campaign/, appended):

  campaign/Props.blend   each prop of data/props/<id>/ an asset object: an empty `prop = "<id>"` showing the prop
                         (game/campaign-tools/catalog/tools/props.py): drag it into a map to place one
  campaign/Items.blend   each glb of data/items/<id>/ (its tiers, its effects) an asset collection, to look at or
                         lay a map's goods out with (never a map's mesh: a map's look is its own)
  campaign/Enemies.blend each glb of data/enemies/<id>/ (its rig's parts, its thrown pieces) an asset collection
  campaign/NPCs.blend    each NPC of data/npcs/<id>/ its look, the game's actor linked from game/Actors.blend
  campaign/blender_assets.cats.txt  Campaign/Props, Campaign/Items/<id>, Campaign/Enemies/<id>, Campaign/NPCs
                         (rebuilt by running this again after a prop, an item or an enemy changes)

Run:  blender -b --factory-startup --python game/campaign-tools/catalog/tools/catalog_build.py -- [<catalog folder>]
(the folder: LONGSHOT_CATALOG, else the campaign's in ~/.local/share/longshot-dev/catalog). Then add the folder as an
Asset Library once (game/campaign-tools/catalog/tools/catalog_setup.py).
"""

import json
import os
import sys
import uuid

import bpy
from mathutils import Euler, Matrix, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import catalog  # noqa: E402

KINDS = ("Land", "Obj", "Npc", "Enemy", "Item")
# (fixed ids: a rebuild keeps each catalog's id, so the assets stay in their places in Blender)
NS = uuid.UUID("6f1c5a3e-2b7d-4c1e-9a52-0f6c3d8e1b74")


def cat_id(path):
    return str(uuid.uuid5(NS, path))


def kind(actor):
    k = actor.split("_", 1)[0]
    return k if k in KINDS else "Other"


def write_cats(folder, paths):
    lines = [
        "# This is an Asset Catalog Definition file for Blender (made by game/campaign-tools/catalog/tools/catalog_build.py).",
        "VERSION 1",
        "",
    ]
    for p in sorted(paths):
        lines.append(f"{cat_id(p)}:{p}:{p.replace('/', '-')}")
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, "blender_assets.cats.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")


def mark_built(file):
    """Every data-block this build made (the file's own, not one it links) marked the game's (catalog.GAME, and which
    asset it is of in catalog.GAME_SOURCE): a mark that stays on it when it is appended or made local into another
    file, so a save and an export find it there (catalog.appended)."""
    of = {}
    for col in bpy.data.collections:
        if col.library is not None:
            continue
        for o in col.all_objects:
            of.setdefault(o, col.name)
            if o.data is not None:
                of.setdefault(o.data, col.name)
            for slot in getattr(o, "material_slots", []):
                if slot.material is not None:
                    of.setdefault(slot.material, col.name)
    for m in bpy.data.materials:
        if m.node_tree is not None:
            for n in m.node_tree.nodes:
                if getattr(n, "image", None) is not None:
                    of.setdefault(n.image, of.get(m, m.name))
    n = 0
    for kind in catalog.GAME_KINDS:
        for d in getattr(bpy.data, kind):
            if d.library is not None:
                continue
            d[catalog.GAME] = 1
            d[catalog.GAME_SOURCE] = f"{file}: {of.get(d, d.name)}"
            n += 1
    return n


# (an actor's collection keeps the stamp of the .glb it was made of: its size and time, kept while they are the same)
STAMP = "longshot_catalog_glb"
# (saved every so many imports: a build stopped half way (a PC out of memory) goes on from there next time)
SAVE_EVERY = 400


def _stamp(path):
    st = os.stat(path)
    return f"{st.st_size}:{int(st.st_mtime)}"


def actors_blend(folder, index):
    """game/Actors.blend: a collection an actor of the catalog, its model imported, marked an asset. Built on the one
    there already: an actor whose .glb is the same is kept, a new or changed one imported, one the catalog no longer
    has removed; saved as it goes, so a build stopped half way goes on next time."""
    out = os.path.join(folder, "game", "Actors.blend")
    if os.path.isfile(out):
        bpy.ops.wm.open_mainfile(filepath=out, load_ui=False)
    else:
        bpy.ops.wm.read_factory_settings(use_empty=True)
    built = os.path.getmtime(out) if os.path.isfile(out) else 0
    have = {c.name: c for c in bpy.data.collections if c.library is None and c.asset_data is not None}

    def drop(col):
        for o in list(col.all_objects):
            bpy.data.objects.remove(o, do_unlink=True)
        bpy.data.collections.remove(col)

    def save():
        mark_built("game/Actors.blend")
        bpy.ops.wm.save_as_mainfile(filepath=out, compress=True, relative_remap=True)

    made = kept = since = 0
    wanted = set()
    for actor, entry in sorted(index.get("actors", {}).items()):
        path = os.path.join(folder, entry.get("file") or "")
        if not entry.get("file") or not os.path.isfile(path):
            continue
        wanted.add(actor)
        stamp = _stamp(path)
        old = have.get(actor)
        # (one of a build before the stamps: kept while its .glb is older than the file)
        if old is not None and (old.get(STAMP) == stamp or (STAMP not in old and os.path.getmtime(path) <= built)):
            old[STAMP] = stamp
            kept += 1
            continue
        if old is not None:
            drop(old)
        before = set(bpy.data.objects)
        had = set(bpy.data.materials)
        try:
            bpy.ops.import_scene.gltf(filepath=path)
        except RuntimeError:
            continue
        new = [o for o in bpy.data.objects if o not in before]
        if not any(o.type == "MESH" for o in new):
            for o in new:
                bpy.data.objects.remove(o, do_unlink=True)
            continue
        catalog.drop_missing([m for m in bpy.data.materials if m not in had])
        col = bpy.data.collections.new(actor)
        bpy.context.scene.collection.children.link(col)
        for o in new:
            for c in list(o.users_collection):
                c.objects.unlink(o)
            col.objects.link(o)
        col.asset_mark()
        col.asset_data.catalog_id = cat_id(f"Game/Actors/{kind(actor)}")
        col.asset_data.description = f"The game's {actor} (your own game's model: never commit or ship it)"
        col[STAMP] = stamp
        made += 1
        since += 1
        if since >= SAVE_EVERY:
            save()
            since = 0
            print(f"catalog_build: Actors.blend saved, {made} imported so far", flush=True)
    gone = [c for n, c in have.items() if n not in wanted and n in bpy.data.collections]
    for col in gone:
        drop(col)
    bpy.data.orphans_purge(do_recursive=True)
    save()
    print(f"catalog_build: Actors.blend: {made} imported, {kept} kept, {len(gone)} removed", flush=True)
    return made + kept


def normal_node(nt, img_node):
    """The game's two-channel normal (x, y) made a full one: z = sqrt(1 - x^2 - y^2), into a Normal Map node."""
    sep = nt.nodes.new("ShaderNodeSeparateColor")
    nt.links.new(img_node.outputs["Color"], sep.inputs["Color"])
    # (x and y from 0..1 to -1..1)
    def to_signed(sock):
        m = nt.nodes.new("ShaderNodeMath")
        m.operation = "MULTIPLY_ADD"
        m.inputs[1].default_value = 2.0
        m.inputs[2].default_value = -1.0
        nt.links.new(sock, m.inputs[0])
        return m.outputs[0]
    x, y = to_signed(sep.outputs[0]), to_signed(sep.outputs[1])
    sq = []
    for s in (x, y):
        p = nt.nodes.new("ShaderNodeMath")
        p.operation = "MULTIPLY"
        nt.links.new(s, p.inputs[0])
        nt.links.new(s, p.inputs[1])
        sq.append(p.outputs[0])
    add = nt.nodes.new("ShaderNodeMath")
    add.operation = "ADD"
    nt.links.new(sq[0], add.inputs[0])
    nt.links.new(sq[1], add.inputs[1])
    one = nt.nodes.new("ShaderNodeMath")
    one.operation = "SUBTRACT"
    one.inputs[0].default_value = 1.0
    nt.links.new(add.outputs[0], one.inputs[1])
    z = nt.nodes.new("ShaderNodeMath")
    z.operation = "SQRT"
    nt.links.new(one.outputs[0], z.inputs[0])
    comb = nt.nodes.new("ShaderNodeCombineColor")
    # (back to 0..1 for the Normal Map node)
    for i, s in enumerate((sep.outputs[0], sep.outputs[1])):
        nt.links.new(s, comb.inputs[i])
    zz = nt.nodes.new("ShaderNodeMath")
    zz.operation = "MULTIPLY_ADD"
    zz.inputs[1].default_value = 0.5
    zz.inputs[2].default_value = 0.5
    nt.links.new(z.outputs[0], zz.inputs[0])
    nt.links.new(zz.outputs[0], comb.inputs[2])
    nm = nt.nodes.new("ShaderNodeNormalMap")
    nt.links.new(comb.outputs[0], nm.inputs["Color"])
    return nm.outputs["Normal"]


def materials_blend(folder, index):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    textures = index.get("textures", {})
    made = 0
    # (a picture the index names and the folder has not is left out: the material without it, or not made at all)
    there = {t for t, file in textures.items() if os.path.isfile(os.path.join(folder, file))}
    for name in sorted(t for t in there if t.endswith("_Alb")):
        base = name[: -len("_Alb")]
        m = bpy.data.materials.new(f"game:{name}")
        m.use_nodes = True
        nt = m.node_tree
        bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
        def image(tex, colour=True):
            n = nt.nodes.new("ShaderNodeTexImage")
            n.image = bpy.data.images.load(os.path.join(folder, textures[tex]), check_existing=True)
            if not colour:
                n.image.colorspace_settings.name = "Non-Color"
            return n
        alb = image(name)
        nt.links.new(alb.outputs["Color"], bsdf.inputs["Base Color"])
        if f"{base}_Nrm" in there:
            nt.links.new(normal_node(nt, image(f"{base}_Nrm", colour=False)), bsdf.inputs["Normal"])
        if f"{base}_Rgh" in there:
            nt.links.new(image(f"{base}_Rgh", colour=False).outputs["Color"], bsdf.inputs["Roughness"])
        # (what a map's export reads: the game's texture by name, as build_kit.game_material sets it)
        m["game_texture"] = name
        m.asset_mark()
        m.asset_data.catalog_id = cat_id("Game/Materials")
        m.asset_data.description = f"The game's {name} (your own game's picture: never commit or ship it)"
        made += 1
    mark_built("game/Materials.blend")
    out = os.path.join(folder, "game", "Materials.blend")
    bpy.ops.wm.save_as_mainfile(filepath=out, compress=True, relative_remap=True)
    return made


# (the game's space (Y up) as Blender's (Z up), as the glTF importer turns the models: x, -z, y)
GAME_TO_BLENDER = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))


def placement_matrix(p):
    """A placement's matrix in Blender's space: the game's translate, rotate (radians, X then Y then Z) and scale."""
    t = Matrix.Translation(Vector(p["position"]))
    r = Euler(p["rotate"], "XYZ").to_matrix().to_4x4()
    s = Matrix.Diagonal((*p["scale"], 1.0))
    return GAME_TO_BLENDER @ t @ r @ s @ GAME_TO_BLENDER.inverted()


def maps_blend(folder, index):
    """game/Maps.blend: each map a collection of instances of Actors.blend's collections, linked."""
    maps = index.get("maps", {})
    if not maps:
        return 0, 0
    bpy.ops.wm.read_factory_settings(use_empty=True)
    actors_file = os.path.join(folder, "game", "Actors.blend")
    wanted = set()
    docs = {}
    for name, entry in maps.items():
        with open(os.path.join(folder, entry["file"]), encoding="utf-8") as f:
            docs[name] = json.load(f)
        wanted |= {p["actor"] for p in docs[name]["placements"]}
    with bpy.data.libraries.load(actors_file, link=True, relative=True) as (src, dst):
        dst.collections = [c for c in src.collections if c in wanted]
    linked = {c.name: c for c in dst.collections if c is not None}
    placed = 0
    for name, doc in sorted(docs.items()):
        col = bpy.data.collections.new(name)
        bpy.context.scene.collection.children.link(col)
        for i, p in enumerate(doc["placements"]):
            src = linked.get(p["actor"])
            ob = bpy.data.objects.new(f"{p['actor']}.{i:04d}", None)
            ob.matrix_world = placement_matrix(p)
            ob["actor"] = p["actor"]
            ob["layer"] = p["layer"]
            if src is not None:
                ob.instance_type = "COLLECTION"
                ob.instance_collection = src
                placed += 1
            else:
                # (an actor with no model in the catalog: a small empty, named, where it stands)
                ob.empty_display_type = "PLAIN_AXES"
                ob.empty_display_size = 0.3
            col.objects.link(ob)
        col.asset_mark()
        col.asset_data.catalog_id = cat_id("Game/Maps")
        col.asset_data.description = f"The game's {name}, as an overlay (your own game's: never commit or ship it)"
    mark_built("game/Maps.blend")
    out = os.path.join(folder, "game", "Maps.blend")
    bpy.ops.wm.save_as_mainfile(filepath=out, compress=True, relative_remap=True)
    return len(docs), placed


def campaign_root(*starts):
    """The campaign whose own data the campaign libraries show: the outermost folder with a mod.toml and a data/ above
    the first start that has one (the working folder, then these tools' own: a submod's tools inside its campaign)."""
    for s in starts:
        found, d = None, os.path.abspath(s)
        while True:
            if os.path.isfile(os.path.join(d, "mod.toml")) and os.path.isdir(os.path.join(d, "data")):
                found = d
            up = os.path.dirname(d)
            if up == d:
                break
            d = up
        if found:
            return found
    return None


REPO = campaign_root(os.getcwd(), HERE) or os.getcwd()


def _import_glb(path):
    """A glb's objects imported, out of every collection: the objects (none when it does not import)."""
    before = set(bpy.data.objects)
    try:
        bpy.ops.import_scene.gltf(filepath=path)
    except RuntimeError as e:
        print(f"catalog_build: {os.path.relpath(path, REPO)}: does not import ({str(e).splitlines()[-1]})")
    new = [o for o in bpy.data.objects if o not in before]
    for o in new:
        for c in list(o.users_collection):
            c.objects.unlink(o)
    return new


def _glbs(folder):
    out = []
    for d, _, names in os.walk(folder):
        out += [os.path.join(d, n) for n in sorted(names) if n.endswith(".glb")]
    return sorted(out)


def _collection_asset(name, objects, catalog_path, description):
    col = bpy.data.collections.new(name)
    bpy.context.scene.collection.children.link(col)
    for o in objects:
        col.objects.link(o)
    col.asset_mark()
    col.asset_data.catalog_id = cat_id(catalog_path)
    col.asset_data.description = description
    return col


def campaign_blends(folder):
    """campaign/{Props,Items,Enemies,NPCs}.blend from this repository's data: how many assets in each."""
    out_dir = os.path.join(folder, "campaign")
    os.makedirs(out_dir, exist_ok=True)
    paths, made = {"Campaign/Props", "Campaign/NPCs"}, {}
    data = os.path.join(REPO, "data")

    # (the props: an empty `prop = "<id>"` each, showing its prop's collection: dragged in (appended), it places one)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    n = 0
    for pid in sorted(os.listdir(os.path.join(data, "props"))) if os.path.isdir(os.path.join(data, "props")) else []:
        glb = os.path.join(data, "props", pid, "prop.glb")
        if not os.path.isfile(glb):
            continue
        objs = _import_glb(glb)
        if not objs:
            continue
        shape = bpy.data.collections.new(f"prop:{pid}")
        shape["prop"] = pid
        for o in objs:
            shape.objects.link(o)
        name = pid
        path = os.path.join(data, "props", pid, "prop.json")
        if os.path.isfile(path):
            with open(path, encoding="utf-8") as f:
                name = (json.load(f).get("name") or {}).get("en", pid)
        em = bpy.data.objects.new(pid, None)
        em["prop"] = pid
        em.instance_type = "COLLECTION"
        em.instance_collection = shape
        bpy.context.scene.collection.objects.link(em)
        em.asset_mark()
        em.asset_data.catalog_id = cat_id("Campaign/Props")
        em.asset_data.description = f"{name}: the campaign's prop data/props/{pid} (drag it into a map: it places one)"
        n += 1
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out_dir, "Props.blend"), compress=True)
    made["Props"] = n

    # (the items' and the enemies' models: an asset collection each glb, under its own catalog)
    for kind_name, sub in (("Items", "items"), ("Enemies", "enemies")):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        n = 0
        base = os.path.join(data, sub)
        for aid in sorted(os.listdir(base)) if os.path.isdir(base) else []:
            for glb in _glbs(os.path.join(base, aid)):
                objs = _import_glb(glb)
                if not objs:
                    continue
                rel = os.path.relpath(glb, os.path.join(base, aid))
                # (to look at in a map, never one of its meshes: marked as the maps' exporter leaves a preview out,
                # `game_body` (game/mods/campaign-maps/tools/export_map.py PREVIEW), so one dragged in is never exported)
                for o in objs:
                    o["game_body"] = 1
                paths.add(f"Campaign/{kind_name}/{aid}")
                _collection_asset(f"{aid}/{rel[:-4]}", objs, f"Campaign/{kind_name}/{aid}",
                                  f"The campaign's data/{sub}/{aid}/{rel}")
                n += 1
        bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out_dir, f"{kind_name}.blend"), compress=True)
        made[kind_name] = n

    # (the NPCs: each its look, the game's actor's collection linked from game/Actors.blend)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    looks = {}
    base = os.path.join(data, "npcs")
    for nid in sorted(os.listdir(base)) if os.path.isdir(base) else []:
        path = os.path.join(base, nid, "npc.json")
        if os.path.isfile(path):
            with open(path, encoding="utf-8") as f:
                doc = json.load(f)
            if doc.get("look"):
                looks[nid] = (doc["look"], (doc.get("name") or {}).get("en", nid))
    actors_file = os.path.join(folder, "game", "Actors.blend")
    n = 0
    if looks and os.path.isfile(actors_file):
        with bpy.data.libraries.load(actors_file, link=True, relative=True) as (src, dst):
            dst.collections = [c for c in src.collections if c in {a for a, _ in looks.values()}]
        linked = {c.name: c for c in dst.collections if c is not None}
        for nid, (actor, name) in looks.items():
            if actor not in linked:
                continue
            em = bpy.data.objects.new(f"npc:{nid}", None)
            em.instance_type = "COLLECTION"
            em.instance_collection = linked[actor]
            _collection_asset(f"npc:{nid}", [em], "Campaign/NPCs",
                              f"{name} (data/npcs/{nid}): the game's {actor} (your own game's model, linked)")
            n += 1
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out_dir, "NPCs.blend"), compress=True, relative_remap=True)
    made["NPCs"] = n
    write_cats(out_dir, paths)
    for leftover in [f for f in os.listdir(out_dir) if f.endswith(".blend1")]:
        os.remove(os.path.join(out_dir, leftover))
    return made


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    folder = args[0] if args else catalog.find(os.getcwd())
    if not folder or not os.path.isfile(os.path.join(folder, "index.json")):
        print("catalog_build: no catalog (Longshot.exe mod catalog writes it)")
        sys.exit(1)
    with open(os.path.join(folder, "index.json"), encoding="utf-8") as f:
        index = json.load(f)
    # (the catalog is the player's own game's: said loudly when its folder is inside the campaign's, where a commit
    # could take it)
    inside = os.path.relpath(os.path.abspath(folder), REPO)
    if not inside.startswith("..") and not os.path.isabs(inside):
        print(f"catalog_build: WARNING the catalog ({folder}) is inside the campaign's folder ({REPO}): it is your "
              "own game's models and pictures, never commit it (keep it outside, or ignored: .gitignore's catalog/)")
    paths = {f"Game/Actors/{k}" for k in (*KINDS, "Other")} | {"Game/Materials", "Game/Maps"}
    # (the game's library is game/ (its catalogs there): the campaign's, campaign/, is a library of its own)
    write_cats(os.path.join(folder, "game"), paths)
    old = os.path.join(folder, "blender_assets.cats.txt")
    if os.path.isfile(old):
        os.remove(old)
    a = actors_blend(folder, index)
    m = materials_blend(folder, index)
    n, placed = maps_blend(folder, index)
    print(
        f"catalog_build: {a} actors in game/Actors.blend, {m} materials in game/Materials.blend, {n} maps in "
        f"game/Maps.blend ({placed} placements with a model) ({folder})"
    )
    made = campaign_blends(folder)
    print("catalog_build: campaign/ " + ", ".join(f"{v} in {k}.blend" for k, v in made.items()))


main()
