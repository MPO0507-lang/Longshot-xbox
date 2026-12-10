"""The catalog never reaches a map's files: a map exported with the game's models and pictures shown
(game/campaign-tools/catalog/tools/catalog.py) is byte for byte the map exported without them, and the same as exported by the maps
submod alone (no catalog submod at all: game/mods/campaign-maps/tools/export_map.py loads it only on the side); a file saved while
they are shown holds none of them; the game's own data appended into the file by mistake (not linked) is refused by
the export and held out of a save, and a game picture appended and then packed into the file is unpacked by the save
(the saved file holds none of its bytes), with Automatically Pack Resources on too.

Run (needs a catalog: Longshot.exe mod catalog; the campaign's maps submod beside this one):
  blender -b --factory-startup data/maps/<map>/map.blend --python game/campaign-tools/catalog/test/test_catalog.py
It prints PASS or FAIL lines and exits 1 on a failure.
"""

import filecmp
import os
import sys
import tempfile

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "tools"))
sys.path.insert(0, os.path.join(HERE, "..", "..", "maps", "tools"))
import catalog  # noqa: E402
import export_map  # noqa: E402
from export_map import export  # noqa: E402

failed = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what)
    if not ok:
        failed.append(what)


def files(d):
    """Every file under `d`, by its path from it (an export writes folders too: a map's look/)."""
    return sorted(os.path.relpath(os.path.join(at, n), d) for at, _, names in os.walk(d) for n in names)


def same(a, b):
    """Whether two exports hold the same files, byte for byte."""
    return files(a) == files(b) and all(filecmp.cmp(os.path.join(a, n), os.path.join(b, n), shallow=False) for n in files(a))


folder = catalog.find(os.path.dirname(bpy.data.filepath))
check(folder is not None, f"a catalog found ({folder})")
if folder is None:
    sys.exit(1)

with tempfile.TemporaryDirectory() as tmp:
    plain, shown_dir, alone = (os.path.join(tmp, n) for n in ("plain", "shown", "alone"))
    for d in (plain, shown_dir, alone):
        os.makedirs(d)
    check(export_map.catalog is catalog, "the exporter loads the catalog submod on the side")
    export(plain)
    # (the maps submod alone: as if no catalog submod were there)
    export_map.catalog = None
    export(alone)
    export_map.catalog = catalog
    check(same(plain, alone), "the maps submod alone (no catalog submod) exports byte for byte the same")
    models, worn = catalog.show()
    check(models > 0 or worn > 0, f"the catalog shows something ({models} models, {worn} materials)")
    export(shown_dir)
    check(catalog.shown(), "still shown after the export")
    names = files(plain)
    check(names == files(shown_dir), f"the same files exported ({len(names)})")
    for n in names:
        check(filecmp.cmp(os.path.join(plain, n), os.path.join(shown_dir, n), shallow=False), f"{n} byte for byte")
    # (a save while shown: the file holds none of it, and it is shown again after)
    saved = os.path.join(tmp, "saved.blend")
    catalog.register()
    bpy.ops.wm.save_as_mainfile(filepath=saved, copy=True, compress=False)
    check(catalog.shown(), "shown again after the save")
    with open(saved, "rb") as f:
        data = f.read()
    check(catalog.CATALOG.encode() not in data, "the saved file holds no __catalog__ collection")
    check(b"textures/" not in data or folder.encode() not in data, "the saved file names no catalog picture")
    # (an overlay: a whole game map linked from Maps.blend and placed as an instance, and a game actor's collection
    # linked into the scene's tree: the export is the same all the same)
    maps_file = os.path.join(folder, "game", "Maps.blend")
    actors_file = os.path.join(folder, "game", "Actors.blend")
    if os.path.isfile(maps_file) and os.path.isfile(actors_file):
        with bpy.data.libraries.load(maps_file, link=True) as (src, dst):
            dst.collections = src.collections[:1]
        with bpy.data.libraries.load(actors_file, link=True) as (src, dst2):
            dst2.collections = src.collections[:1]
        inst = bpy.data.objects.new("overlay", None)
        inst.instance_type = "COLLECTION"
        inst.instance_collection = dst.collections[0]
        bpy.context.scene.collection.objects.link(inst)
        bpy.context.scene.collection.children.link(dst2.collections[0])
        overlay = os.path.join(tmp, "overlay")
        os.makedirs(overlay)
        export(overlay)
        check(same(plain, overlay), f"with a game map ({dst.collections[0].name}) and an actor linked in: byte for byte the same")
        check(inst.name in bpy.context.scene.objects, "the overlay back in the scene after the export")
    else:
        check(False, "Maps.blend and Actors.blend built (game/campaign-tools/catalog/tools/catalog_build.py)")
    # (the game's asset appended by mistake, not linked: the export refuses it and writes nothing, a save holds none of
    # its geometry and says so, the panel's removal takes it out, and the export is the same again)
    if os.path.isfile(actors_file):
        with bpy.data.libraries.load(actors_file, link=False) as (src, dst3):
            # (one the overlay has not linked already: appending a linked one keeps its objects linked)
            dst3.collections = [next(c for c in src.collections if c.startswith("Obj_") and c not in bpy.data.collections)]
        got = dst3.collections[0]
        bpy.context.scene.collection.children.link(got)
        found = catalog.appended()
        check(found and all(catalog.GAME_SOURCE in d.keys() for _, d in found),
              f"an appended Obj asset found, marked ({got.name}: {len(found)} data-blocks)")
        refused_dir = os.path.join(tmp, "refused")
        os.makedirs(refused_dir)
        try:
            export(refused_dir)
            check(False, "the export refuses the appended asset")
        except ValueError as e:
            check(got.name in str(e) or "appended" in str(e), "the export refuses the appended asset, naming it")
        check(not os.listdir(refused_dir), "nothing written by the refused export")
        meshes = sorted(d.name for k, d in found if k == "meshes")
        verts = {n: len(bpy.data.meshes[n].vertices) for n in meshes}
        bad_save = os.path.join(tmp, "appended.blend")
        bpy.ops.wm.save_as_mainfile(filepath=bad_save, copy=True, compress=False)
        check(all(len(bpy.data.meshes[n].vertices) == verts[n] for n in meshes), "the session keeps the meshes after the save")
        with bpy.data.libraries.load(bad_save, link=True) as (src, dst4):
            dst4.meshes = [n for n in src.meshes if n in meshes]
        saved_verts = [len(m.vertices) for m in dst4.meshes if m is not None]
        check(meshes and saved_verts and not any(saved_verts),
              f"the saved file holds none of the game's geometry ({len(meshes)} meshes, saved vertices {sum(saved_verts)})")
        for m in list(dst4.meshes):
            if m is not None:
                bpy.data.meshes.remove(m)
        removed = catalog.remove_appended()
        check(removed == len(found) and not catalog.appended(), f"the panel's removal takes them out ({removed})")
        again_dir = os.path.join(tmp, "again")
        os.makedirs(again_dir)
        export(again_dir)
        check(same(plain, again_dir),
              "removed: the export is byte for byte the same again")
    # (a game picture appended and then PACKED into the file, the one way a game texture's bytes would be saved in a
    # map's file: the save unpacks it and says so, the saved file holds none of its bytes, the export refuses it. The
    # picture is made here (noise, in a stand-in catalog folder of this test's own), marked as catalog_build marks the
    # game's: nothing of a real catalog is packed, even for the time of the test)
    stand_in = os.path.join(tmp, "stand-in-catalog")
    os.makedirs(os.path.join(stand_in, "game", "textures"))
    with open(os.path.join(stand_in, "index.json"), "w", encoding="utf-8") as f:
        f.write('{"catalog": 1, "notice": "a test\'s stand-in: generated noise, not a game\'s"}\n')
    png = os.path.join(stand_in, "game", "textures", "Test_Packed_Alb.png")
    made = bpy.data.images.new("made", 32, 32)
    made.pixels = [((i * 7919 + 13) * 2654435761 % 251) / 250.0 for i in range(32 * 32 * 4)]
    made.filepath_raw, made.file_format = png, "PNG"
    made.save()
    bpy.data.images.remove(made)
    with open(png, "rb") as f:
        png_bytes = f.read()
    # (what a packed copy would put in the file: a run of the picture's own compressed bytes)
    needle = png_bytes[len(png_bytes) // 2 :][:64]

    def game_picture(name):
        img = bpy.data.images.load(png, check_existing=False)
        img.name = name
        img[catalog.GAME] = 1
        img[catalog.GAME_SOURCE] = "game/Materials.blend: game:Test_Packed_Alb"
        img.use_fake_user = True
        return img

    def saved(name):
        path = os.path.join(tmp, name)
        bpy.ops.wm.save_as_mainfile(filepath=path, copy=True, compress=False)
        with open(path, "rb") as f:
            return f.read()

    pic = game_picture("Test_Packed_Alb")
    pic.pack()
    check(len(pic.packed_files) == 1 and catalog.packed_pictures() == [pic], "a packed game picture found")
    check(any("PACKED" in line for line in catalog.appended_report()), "the report names it as packed")
    # (the control: saved with the handlers off, the file does hold the picture's bytes, so the needle is a real test)
    handlers = [(lst, [h for h in lst if h in (catalog._pre, catalog._post)])
                for lst in (bpy.app.handlers.save_pre, bpy.app.handlers.save_post)]
    for lst, mine in handlers:
        for h in mine:
            lst.remove(h)
    check(needle in saved("control.blend"), "control: without the save handler the packed picture is in the file")
    for lst, mine in handlers:
        lst.extend(mine)
    check(len(pic.packed_files) == 1, "still packed before the guarded save")
    data = saved("packed.blend")
    check(needle not in data, "the saved file holds none of the packed game picture's bytes")
    check(len(pic.packed_files) == 0 and bpy.path.abspath(pic.filepath) == png,
          "the picture is unpacked for good, naming the catalog's file")
    check(not os.path.exists(os.path.join(tmp, "textures")) and sorted(os.listdir(os.path.dirname(png))) ==
          ["Test_Packed_Alb.png"], "unpacking wrote no copy of the picture to disk")
    check(catalog.HELD == ["Test_Packed_Alb"], f"the panel is told which were held out ({catalog.HELD})")
    with bpy.data.libraries.load(os.path.join(tmp, "packed.blend"), link=True) as (src, dst5):
        dst5.images = [n for n in src.images if n == "Test_Packed_Alb"]
    back = [i for i in dst5.images if i is not None]
    check(len(back) == 1 and len(back[0].packed_files) == 0 and bpy.path.abspath(back[0].filepath) == png,
          "read back from the saved file: not packed, a path into the catalog")
    for i in back:
        bpy.data.images.remove(i)
    packed_dir = os.path.join(tmp, "packed-export")
    os.makedirs(packed_dir)
    try:
        export(packed_dir)
        check(False, "the export refuses the appended picture")
    except ValueError as e:
        check("Test_Packed_Alb" in str(e), "the export still refuses the appended picture, naming it")
    check(not os.listdir(packed_dir), "nothing written by the refused export")
    # (Automatically Pack Resources packs every picture after the save's handlers: the game's is kept out of that too)
    bpy.data.use_autopack = True
    own = bpy.data.images.load(png, check_existing=False)
    own.name = "Own_Picture"
    own.use_fake_user = True
    data = saved("autopack.blend")
    check(len(own.packed_files) == 1, "autopack: a picture of the map's own is packed by the save")
    check(len(pic.packed_files) == 0 and bpy.path.abspath(pic.filepath) == png,
          "autopack: the game picture is not packed, its path back after the save")
    with bpy.data.libraries.load(os.path.join(tmp, "autopack.blend"), link=True) as (src, dst6):
        dst6.images = [n for n in src.images if n in ("Test_Packed_Alb", "Own_Picture")]
    back = {i.name: i for i in dst6.images if i is not None}
    check(len(back) == 2 and len(back["Own_Picture"].packed_files) == 1
          and len(back["Test_Packed_Alb"].packed_files) == 0,
          "autopack: read back from the saved file, the map's own picture packed and the game's not")
    for i in back.values():
        bpy.data.images.remove(i)
    bpy.data.use_autopack = False
    bpy.data.images.remove(own)
    removed = catalog.remove_appended()
    check(removed == 1 and not catalog.appended() and not catalog.HELD, f"the panel's removal takes it out ({removed})")
    catalog.hide()
    check(not catalog.shown(), "hidden: nothing left")
    left = [d.name for k in ("objects", "meshes", "materials", "images", "collections") for d in getattr(bpy.data, k)
            if catalog.MARK in d.keys()]
    check(not left, f"nothing marked left ({left[:5]})")
    again = catalog.show()
    check(again == (models, worn), f"shown again the same ({again} == {(models, worn)})")

print("catalog test:", "FAIL" if failed else "PASS")
sys.exit(1 if failed else 0)
