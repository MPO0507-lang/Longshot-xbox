"""The game's own models and textures shown in a map's Blender file while you work, from the local catalog
`Longshot.exe mod catalog` writes from your own game (docs/modding/tools.md#catalog): each `actor = "<Actor>"` empty
shows that actor's model, and each material with a `game_texture` shows that picture.

Nothing of it is ever saved or exported: what is shown is linked on the side (a hidden collection `__catalog__`, image
nodes marked `catalog`), taken away before every save (a save_pre handler) and every export (export_map.export calls
`away`), and shown again after. The game's data appended into the file by mistake (`appended`) is refused by an export
and held out of a save: its meshes written empty, its pictures unpacked when they were packed into the file. The
catalog is your game's: never commit or ship any of it.

Where the catalog is: the env LONGSHOT_CATALOG (the folder itself), else ~/.local/share/longshot-dev/catalog/<mod id>
(a Longshot developer's shared folder; mod.toml's id, its `/` a `.`), else the builder's cache's catalog/<mod id> (mod
catalog's default --out: $LONGSHOT_CACHE/catalog, else Linux's ~/.cache/longshot/launcher/work/longshot-builder/catalog).
On Windows or macOS, or with the catalog written anywhere else (--out), set LONGSHOT_CATALOG.

In Blender: run `show()` (or the add-on's button "Show the game's models": catalog_setup.py beside this file),
`hide()` to take it away.

Other submods draw their own previews with it, on the side (the catalog submod knows none of them): a
`tools/catalog_preview.py` in a submod of the open map's campaign (or beside this submod) with `show(scene, col)` is
called by each `show`, to draw what it will under the hidden collection `col`, each object, collection and data-block it
makes marked `catalog` (MARK), so `hide`, a save and an export take it away with the rest (game/campaign-tools/catalog/docs/catalog.md).
"""

import contextlib
import importlib.util
import json
import os
import re
import sys

import bpy

CATALOG = "__catalog__"
MARK = "catalog"
# (the mark catalog_build puts on every data-block of the game's libraries (game/*.blend), and which asset it is of:
# it stays on a data-block appended or made local into a map's file, where it must never be: `appended`)
GAME = "longshot_catalog"
GAME_SOURCE = "longshot_catalog_source"
GAME_KINDS = ("objects", "meshes", "materials", "images", "collections")


def _mod_id(start):
    d = os.path.abspath(start)
    while True:
        p = os.path.join(d, "mod.toml")
        if os.path.isfile(p):
            with open(p, encoding="utf-8") as f:
                m = re.search(r'^\s*id\s*=\s*"([^"]+)"', f.read(), re.M)
            if m:
                return m.group(1)
        up = os.path.dirname(d)
        if up == d:
            return None
        d = up


def find(start=None):
    """The catalog's folder (its index.json there), or None."""
    env = os.environ.get("LONGSHOT_CATALOG")
    if env and os.path.isfile(os.path.join(env, "index.json")):
        return env
    start = start or (os.path.dirname(bpy.data.filepath) if bpy.data.filepath else os.getcwd())
    # (the campaign root's id: the outermost mod.toml, a map's folder being inside an inline submod's or the root's)
    ids = []
    d = os.path.abspath(start)
    while True:
        if os.path.isfile(os.path.join(d, "mod.toml")):
            ids.append(_mod_id(d))
        up = os.path.dirname(d)
        if up == d:
            break
        d = up
    # (the shared development folder first, then the builder's own cache, mod catalog's default --out)
    roots = [os.path.expanduser("~/.local/share/longshot-dev/catalog")]
    cache = os.environ.get("LONGSHOT_CACHE")
    roots += [os.path.join(cache, "catalog")] if cache else []
    roots += [os.path.expanduser("~/.cache/longshot/launcher/work/longshot-builder/catalog")]
    for mod_id in reversed([i for i in ids if i]):
        for root in roots:
            p = os.path.join(root, mod_id.replace("/", "."))
            if os.path.isfile(os.path.join(p, "index.json")):
                return p
    return None


def _index(folder):
    with open(os.path.join(folder, "index.json"), encoding="utf-8") as f:
        return json.load(f)


def _hidden_collection(scene):
    col = bpy.data.collections.get(CATALOG)
    if col is None:
        col = bpy.data.collections.new(CATALOG)
        col[MARK] = 1
    if col.name not in scene.collection.children:
        scene.collection.children.link(col)
    col.hide_render = False
    col.hide_select = True
    return col


def drop_missing(materials):
    """Each material's image nodes whose picture the catalog has not (a texture it could not decode) taken out: the
    material keeps its plain colour instead of Blender's magenta."""
    for m in materials:
        if not m.use_nodes:
            continue
        for n in [n for n in m.node_tree.nodes if n.type == "TEX_IMAGE"]:
            if n.image is None or not os.path.isfile(bpy.path.abspath(n.image.filepath)):
                m.node_tree.nodes.remove(n)


def _model(folder, entry, actor, col):
    """The actor's model as a collection of its own (imported once, its objects marked), or None."""
    name = f"{CATALOG}:{actor}"
    have = bpy.data.collections.get(name)
    if have is not None:
        return have
    path = os.path.join(folder, entry.get("file") or "")
    if not entry.get("file") or not os.path.isfile(path):
        return None
    before = set(bpy.data.objects)
    had = {k: set(getattr(bpy.data, k)) for k in ("meshes", "materials", "images")}
    try:
        bpy.ops.import_scene.gltf(filepath=path)
    except RuntimeError as e:
        print(f"catalog: {actor}: its model does not import ({str(e).splitlines()[-1]})")
        for o in [o for o in bpy.data.objects if o not in before]:
            bpy.data.objects.remove(o, do_unlink=True)
        return None
    new = [o for o in bpy.data.objects if o not in before]
    if not any(o.type == "MESH" for o in new):
        for o in new:
            bpy.data.objects.remove(o, do_unlink=True)
        return None
    # (what the import made beside its objects, marked: taken away with them, and its materials, which carry the
    # game's texture names in their extras, never taken for a map's own)
    for k, was in had.items():
        for d in getattr(bpy.data, k):
            if d not in was:
                d[MARK] = 1
    drop_missing([m for m in bpy.data.materials if m not in had["materials"]])
    mc = bpy.data.collections.new(name)
    mc[MARK] = 1
    for o in new:
        for c in list(o.users_collection):
            c.objects.unlink(o)
        mc.objects.link(o)
        o[MARK] = 1
        o.hide_select = True
        # (the glb's +Y up made Blender's +Z up by the importer; a game actor's model faces +Z, which the map's empties
        # turn as the game does: nothing more to do)
    col.children.link(mc)
    # (the model collection itself is only instanced: excluded from the view layer, drawn through its instances)
    for lc in bpy.context.view_layer.layer_collection.children:
        if lc.collection == col:
            for k in lc.children:
                if k.collection == mc:
                    k.exclude = True
    return mc


HERE = os.path.dirname(os.path.abspath(__file__))


def previews():
    """The other submods' previews (`tools/catalog_preview.py`): those of the open map's campaign (its `mods/`), and
    those beside this submod (its own campaign's), each loaded once, its tools folder on the path."""
    homes = []
    d = os.path.dirname(os.path.abspath(bpy.data.filepath)) if bpy.data.filepath else None
    while d:
        if os.path.isdir(os.path.join(d, "mods")):
            homes.append(os.path.join(d, "mods"))
        up = os.path.dirname(d)
        d = None if up == d else up
    homes.append(os.path.abspath(os.path.join(HERE, "..", "..")))
    out, seen = [], set()
    for home in homes:
        for sub in sorted(os.listdir(home)) if os.path.isdir(home) else []:
            path = os.path.join(home, sub, "tools", "catalog_preview.py")
            if not os.path.isfile(path) or os.path.realpath(path) in seen:
                continue
            seen.add(os.path.realpath(path))
            name = f"catalog_preview_{sub.replace('-', '_')}"
            mod = sys.modules.get(name)
            if mod is None or getattr(mod, "__file__", None) != path:
                tools = os.path.dirname(path)
                if tools not in sys.path:
                    sys.path.insert(0, tools)
                spec = importlib.util.spec_from_file_location(name, path)
                mod = importlib.util.module_from_spec(spec)
                spec.loader.exec_module(mod)
                sys.modules[name] = mod
            out.append(mod)
    return out


def show(scene=None, folder=None):
    """Show the catalog in `scene`: each actor empty's model, each game_texture material's picture, and the other
    submods' previews (`previews`). How many models (and previews' things), how many pictures."""
    scene = scene or bpy.context.scene
    folder = folder or find()
    col = _hidden_collection(scene)
    extra = 0
    for p in previews():
        try:
            extra += p.show(scene, col) or 0
        except Exception as e:  # (a submod's preview failing never stops the catalog's own)
            print(f"catalog: {p.__file__}: {e}")
    if not folder:
        print(f"catalog: none found (Longshot.exe mod catalog writes it; LONGSHOT_CATALOG names it); {extra} previewed")
        if not extra:
            hide(scene)
        return extra, 0
    index = _index(folder)
    actors = index.get("actors", {})
    shown = 0
    for ob in list(scene.objects):
        if ob.type != "EMPTY" or MARK in ob.keys():
            continue
        actor = ob.get("actor")
        if not actor or actor not in actors:
            continue
        mc = _model(folder, actors[actor], str(actor), col)
        if mc is None:
            continue
        inst = bpy.data.objects.new(f"{CATALOG}:{ob.name}", None)
        inst.instance_type = "COLLECTION"
        inst.instance_collection = mc
        inst[MARK] = 1
        inst.hide_select = True
        col.objects.link(inst)
        inst.parent = ob
        # (the empty points its arrow along -Y after its -90 degree x turn (map_kit.empty): the instance undoes that
        # turn so the model stands up, keeping the empty's heading and size)
        inst.rotation_euler = (1.5707963267948966, 0.0, 0.0)
        shown += 1
    textures = index.get("textures", {})
    worn = 0
    for m in bpy.data.materials:
        name = m.get("game_texture")
        # (a linked material (a library's: Materials.blend's wears its picture already) is never touched)
        if m.library or MARK in m.keys() or not name or name not in textures or not m.use_nodes:
            continue
        nodes = m.node_tree.nodes
        if any(MARK in n.keys() for n in nodes):
            continue
        bsdf = next((n for n in nodes if n.type == "BSDF_PRINCIPLED"), None)
        if bsdf is None:
            continue
        picture = os.path.join(folder, textures[name])
        # (a picture the index names and the folder has not: the material keeps its plain colour, the rest is shown)
        if not os.path.isfile(picture):
            print(f"catalog: {name}: its picture is not in the catalog ({textures[name]}): run mod catalog again")
            continue
        img = bpy.data.images.load(picture, check_existing=True)
        img[MARK] = 1
        tex = nodes.new("ShaderNodeTexImage")
        tex.image = img
        tex[MARK] = 1
        tex.label = f"game:{name} (catalog: never saved)"
        m.node_tree.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
        worn += 1
    print(f"catalog: {shown} models and {extra} previews shown, {worn} materials wear the game's textures ({folder})")
    return shown + extra, worn


def _overlay(d):
    """Whether `d` is the catalog's overlay (MARK), not the game's data appended into the file by mistake (GAME, local:
    left to the save's hold-out and to remove_appended, never dropped behind the user's back)."""
    return MARK in d.keys() and not (d.library is None and GAME in d.keys())


def hide(scene=None):
    """Take the catalog away again: nothing of it left in the file."""
    for m in bpy.data.materials:
        if m.library or not m.use_nodes:
            continue
        for n in [n for n in m.node_tree.nodes if MARK in n.keys()]:
            m.node_tree.nodes.remove(n)
    for ob in [o for o in bpy.data.objects if _overlay(o)]:
        bpy.data.objects.remove(ob, do_unlink=True)
    for c in [c for c in bpy.data.collections if _overlay(c)]:
        bpy.data.collections.remove(c)
    for block in (bpy.data.meshes, bpy.data.materials, bpy.data.images):
        for d in [d for d in block if _overlay(d)]:
            block.remove(d)


def shown():
    """Whether the catalog is shown in this file."""
    return bpy.data.collections.get(CATALOG) is not None or any(MARK in i.keys() for i in bpy.data.images)


def _game_file(path):
    """Whether a .blend at `path` is a catalog's: a folder above it holds an index.json with the game-data notice."""
    d = os.path.dirname(os.path.abspath(bpy.path.abspath(path)))
    for _ in range(4):
        idx = os.path.join(d, "index.json")
        if os.path.isfile(idx):
            with open(idx, encoding="utf-8") as f:
                head = f.read(4096)
            if '"notice"' in head and '"catalog"' in head:
                return True
        up = os.path.dirname(d)
        if up == d:
            break
        d = up
    return False


def is_game(id_data):
    """Whether a data-block comes from a catalog's .blend (linked from Actors, Materials or Maps.blend)."""
    lib = getattr(id_data, "library", None)
    return lib is not None and _game_file(lib.filepath)


def _overlay_parts(scene):
    """What the scene holds of a catalog's files: its objects (linked, an instance of a catalog's collection, a mesh
    of one) and its collections linked in the scene's tree, with where each is linked."""
    obs = []
    for ob in scene.objects:
        if MARK in ob.keys():
            continue
        game = is_game(ob) or (ob.data is not None and is_game(ob.data))
        game = game or (ob.instance_type == "COLLECTION" and ob.instance_collection is not None
                        and is_game(ob.instance_collection))
        if game:
            obs.append((ob, [c for c in ob.users_collection if not is_game(c)]))
    cols = []

    def walk(parent):
        for child in list(parent.children):
            if is_game(child):
                cols.append((parent, child))
            elif not child.library:
                walk(child)

    walk(scene.collection)
    return obs, cols


@contextlib.contextmanager
def away(scene=None):
    """The catalog taken away for the time of a save or an export, shown again after when it was; and, for an export,
    an overlay of a catalog's (Maps.blend linked in, a game actor's collection dragged in): out of the scene for that
    time, so nothing of the game's is ever exported."""
    scene = scene or bpy.context.scene
    was = shown()
    if was:
        hide(scene)
    obs, cols = _overlay_parts(scene)
    for parent, child in cols:
        parent.children.unlink(child)
    for ob, where in obs:
        for c in where:
            c.objects.unlink(ob)
    try:
        yield
    finally:
        for ob, where in obs:
            for c in where:
                if ob.name not in c.objects:
                    c.objects.link(ob)
        for parent, child in cols:
            if child.name not in parent.children:
                parent.children.link(child)
        if was:
            show(scene)


def appended():
    """The game's data-blocks this file holds as its own: appended, or linked then made local, from the catalog's
    libraries (their GAME mark), where the file should only link them. Each `(kind, data-block)`. (A library override
    holds no game data of its own: not one.)"""
    out = []
    for kind in GAME_KINDS:
        for d in getattr(bpy.data, kind):
            # (no MARK test: the catalog's own models carry MARK from their .glb's extras, and an appended one keeps
            # it; what `show` makes never carries GAME)
            if d.library is None and d.override_library is None and GAME in d.keys():
                out.append((kind, d))
    return out


FIX = ("remove it (N > Longshot > \"Remove appended game assets\") and add it again from the \"Longshot game\" "
       "asset library, linked (the library's Import Method: Link)")


def appended_report(found=None):
    """The lines naming each appended game data-block and how to fix it; [] when there is none."""
    found = appended() if found is None else found
    if not found:
        return []
    lines = [f"{len(found)} of the game's data-blocks are this file's own (appended or made local from the catalog), "
             f"never to be saved or exported: {FIX}"]
    for kind, d in found:
        packed = ", PACKED into this file: a save unpacks it" if kind == "images" and len(d.packed_files) else ""
        lines.append(f"  {kind[:-1]} {d.name} ({d.get(GAME_SOURCE, '?')}{packed})")
    return lines


class AppendedGameData(ValueError):
    """The file holds the game's own data (appended from the catalog): an export refuses it."""


def refuse_appended():
    """Raises AppendedGameData naming them when the file holds any (export_map calls it before an export)."""
    lines = appended_report()
    if lines:
        raise AppendedGameData("\n".join(lines))


def remove_appended():
    """The appended game data-blocks taken out of the file (objects first, then what they used): how many."""
    found = appended()
    order = {k: i for i, k in enumerate(GAME_KINDS)}
    n = 0
    for kind, d in sorted(found, key=lambda kd: order[kd[0]]):
        block = getattr(bpy.data, kind)
        if d.name in block and block[d.name] == d:
            block.remove(d)
            n += 1
    HELD[:] = []
    return n


def packed_pictures(found=None):
    """The appended game pictures packed into this file (File > External Data > Pack Resources): the one way a game
    texture's bytes would be saved in a map's file. A save unpacks them (`_unpack`)."""
    found = appended() if found is None else found
    return [d for kind, d in found if kind == "images" and len(d.packed_files)]


# (the game's pictures the last save held out of the file, by name: the panel says so until they are removed)
HELD = []


def _unpack(found):
    """For a save: each appended game picture that is packed, unpacked for good (its packed bytes dropped, never
    written to disk: the image names the catalog's own file again, as one never packed does). Their names."""
    names = []
    for img in packed_pictures(found):
        img.unpack(method="REMOVE")
        names.append(img.name)
    return names


def _unpath(found):
    """For a save with Automatically Pack Resources on, which packs every picture of the file after the save's
    handlers: each appended game picture's path taken away for the time of the save, so Blender finds no file to
    pack (the saved file holds the image's name, no path and no bytes). `(name, path)` each, for `_repath`."""
    kept = []
    for kind, d in found:
        if kind == "images" and d.filepath_raw:
            kept.append((d.name, d.filepath_raw))
            d.filepath_raw = ""
    return kept


def _repath(kept):
    for name, path in kept:
        img = bpy.data.images.get((name, None))
        if img is not None:
            # (the automatic pack found no file; had it packed one all the same, it is dropped here)
            if len(img.packed_files):
                img.unpack(method="REMOVE")
            img.filepath_raw = path


def _scrub(found=None):
    """For a save: the appended game meshes held out of the file (Blender cannot refuse a save from a handler): each
    one's geometry moved to a copy no one uses (never written), the mesh left empty, put back after the save."""
    kept = []
    for kind, d in appended() if found is None else found:
        if kind == "meshes":
            copy = d.copy()
            copy.use_fake_user = False
            d.clear_geometry()
            kept.append((d.name, copy))
    return kept


def _unscrub(kept):
    for name, copy in kept:
        me = bpy.data.meshes.get(name)
        if me is None:
            continue
        me.user_remap(copy)
        bpy.data.meshes.remove(me)
        copy.name = name


def _alarm(lines):
    """The report in Blender: printed, and in the window (an error popup) when there is one."""
    for line in lines:
        print(f"catalog: ERROR {line}")
    wm = bpy.context.window_manager if bpy.context else None
    if wm is not None and wm.windows and not bpy.app.background:
        def draw(self, _ctx):
            for line in lines[:16]:
                self.layout.label(text=line.strip(), icon="ERROR")

        wm.popup_menu(draw, title="Saved without the game's appended data", icon="ERROR")


def _pre(_):
    if shown():
        hide()
        bpy.app.driver_namespace["catalog_reshow"] = True
    HELD[:] = []
    found = appended()
    lines = appended_report(found)
    if lines:
        unpacked = _unpack(found)
        if unpacked:
            lines.append(f"{len(unpacked)} of the game's pictures were packed into this file: unpacked, the saved file "
                         f"holds none of their bytes (never pack a game picture): {', '.join(unpacked)}")
        unpathed = _unpath(found) if bpy.data.use_autopack else []
        if unpathed:
            lines.append(f"Automatically Pack Resources is on: {len(unpathed)} of the game's pictures kept out of the "
                         f"pack (saved with no path): {', '.join(n for n, _ in unpathed)}")
        HELD[:] = sorted(set(unpacked) | {n for n, _ in unpathed})
        bpy.app.driver_namespace["catalog_appended"] = (_scrub(found), lines, unpathed)


def _post(_):
    kept, lines, unpathed = bpy.app.driver_namespace.pop("catalog_appended", ([], [], []))
    _unscrub(kept)
    _repath(unpathed)
    if lines:
        _alarm(lines)
    if bpy.app.driver_namespace.pop("catalog_reshow", False):
        show()


def register():
    """The save handlers: never a catalog in a saved file."""
    for lst, fn in ((bpy.app.handlers.save_pre, _pre), (bpy.app.handlers.save_post, _post)):
        if all(getattr(h, "__name__", "") != fn.__name__ for h in lst):
            lst.append(fn)
