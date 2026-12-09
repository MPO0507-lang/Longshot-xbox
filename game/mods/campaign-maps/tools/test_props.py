"""The campaign's props in a map (game/mods/campaign-maps/tools/props.py): a map with two crates (data/props/crate) exports their
meshes in its look where the empties stand (one by a flag: in that piece's file), their walls in map.glb, no node of
the empties, and leaves nothing behind in the file; the preview draws them and a save takes it away.

Run: blender -b --factory-startup --python game/mods/campaign-maps/tools/test_props.py
It prints PASS or FAIL lines and exits 1 on a failure.
"""

import json
import math
import os
import struct
import sys
import tempfile

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "..", "catalog", "tools"))
import catalog  # noqa: E402  (the catalog submod's: its preview and its campaign library; the export needs none)
import props  # noqa: E402
from export_map import export  # noqa: E402
from map_kit import begin, box, empty, prop  # noqa: E402

failed = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what)
    if not ok:
        failed.append(what)


def glb_json(path):
    with open(path, "rb") as f:
        data = f.read()
    n = struct.unpack_from("<I", data, 12)[0]
    return json.loads(data[20 : 20 + n])


def counts():
    return {k: len(getattr(bpy.data, k)) for k in ("objects", "meshes", "materials", "images", "collections")}


begin()
box("Ground", (0, 0, -0.5), (20, 20, 1))
empty("Start", (0, 0, 0), start="Start")
prop("Crate0", "crate", (3.0, 2.0, 0.0), turn=90)
prop("Crate1", "crate", (-2.0, 1.0, 0.0), presence="CratesHere")
before = counts()
with tempfile.TemporaryDirectory() as tmp:
    export(tmp)
    files = sorted(os.listdir(tmp))
    check("piece-CratesHere.glb" in files, f"the flagged crate in its piece's file ({files})")
    look = glb_json(os.path.join(tmp, "look.glb"))
    names = [n.get("name", "") for n in look.get("nodes", [])]
    check(any(n.startswith("Crate0.") for n in names), "the first crate's meshes in look.glb")
    check(not any(n.startswith("Crate1.") for n in names), "the flagged crate not in look.glb")
    check(any(img.get("uri", "").startswith("game:") or img.get("name", "").startswith("game:")
              for img in look.get("images", [])), "its materials wear the game's textures by name")
    m = glb_json(os.path.join(tmp, "map.glb"))
    mnodes = {n.get("name", ""): n for n in m.get("nodes", [])}
    check("Crate0" not in mnodes and "Crate1" not in mnodes, "no node of the prop empties in map.glb")
    wall = mnodes.get("Crate0.wall0")
    check(wall is not None and (wall.get("extras") or {}).get("wall") == 1, "the crate's wall in map.glb")
    if wall is not None:
        # (the empty at Blender (3, 2, 0) turned 90: the wall's middle at (3, 2, 0.375), glTF (x, z, -y))
        t = wall.get("translation", [0, 0, 0])
        check(all(abs(a - b) < 1e-3 for a, b in zip(t, (3.0, 0.375, -2.0))), f"the wall where the crate stands ({t})")
    check(not any(n.startswith("Crate0.") and n != "Crate0.wall0" for n in mnodes),
          "the crate's meshes only drawn (its walls hold Link)")
after = counts()
check(after == before, f"nothing left after the export ({after} == {before})")
check(all("game_body" not in o.keys() for o in bpy.data.objects), "no mark left on the empties")

# (the preview: drawn under the empties, taken away by a save)
shown, _ = catalog.show()
check(shown >= 2, f"the preview shows the props ({shown})")
inst = bpy.data.objects.get("__catalog__:Crate0")
check(inst is not None and inst.parent == bpy.data.objects["Crate0"], "a crate drawn under its empty")
with tempfile.TemporaryDirectory() as tmp:
    catalog.register()
    path = os.path.join(tmp, "t.blend")
    bpy.ops.wm.save_as_mainfile(filepath=path, compress=False)
    with open(path, "rb") as f:
        data = f.read()
    check(b"__catalog__:prop:crate" not in data, "the saved file holds no preview")
    check(catalog.shown(), "shown again after the save")
catalog.hide()
check(counts() == before, f"hidden: nothing left ({counts()} == {before})")

# (the campaign library's asset: dragged in (appended), a prop's empty of the map's own, its copy let go when shown)
folder = catalog.find(HERE)
lib = os.path.join(folder, "campaign", "Props.blend") if folder else ""
if os.path.isfile(lib):
    with bpy.data.libraries.load(lib, link=False) as (src, dst):
        dst.objects = ["crate"]
    em = dst.objects[0]
    bpy.context.scene.collection.objects.link(em)
    em.location = (0.0, 4.0, 0.0)
    check(em.get("prop") == "crate" and em.library is None, "the library's crate appended: a prop empty of the map's")
    with tempfile.TemporaryDirectory() as tmp:
        export(tmp)
        m = glb_json(os.path.join(tmp, "map.glb"))
        check(any(n.get("name") == f"{em.name}.wall0" for n in m.get("nodes", [])), "the dragged-in crate exported")
    catalog.show()
    check(em.instance_collection is None, "shown: the appended copy let go, the repository's prop drawn")
    catalog.hide()
else:
    check(False, "campaign/Props.blend built (game/campaign-tools/catalog/tools/catalog_build.py)")

print("FAILED:" if failed else "ALL PASS", len(failed))
sys.exit(1 if failed else 0)
