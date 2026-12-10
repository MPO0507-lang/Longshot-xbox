"""A game map's edit (game/campaign-tools/catalog/tools/game_map.py): opened unchanged it has no change; one placement moved, one
removed and one added export those three ops alone, byte for byte the same twice; opened again from its file, the
scene is the same edit (no change found, the same file written again).

Run (needs a catalog with the map: Longshot.exe mod catalog --maps KakarikoVillage_Child):
  blender -b --factory-startup --python game/campaign-tools/catalog/test/test_game_map.py [-- <Map>]
It writes nothing in the repository (a scratch campaign folder) and prints PASS or FAIL lines; exits 1 on a failure.
"""

import json
import os
import shutil
import sys
import tempfile

import bpy
from mathutils import Matrix

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "tools"))
import catalog  # noqa: E402
import game_map  # noqa: E402

failed = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what)
    if not ok:
        failed.append(what)


args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
MAP = args[0] if args else "KakarikoVillage_Child"
REPO = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
folder = catalog.find(REPO)
check(folder is not None, f"a catalog ({folder})")
if folder is None:
    sys.exit(1)

with tempfile.TemporaryDirectory() as tmp:
    # (a scratch campaign: the root's mod.toml (its id finds the catalog), an empty data/)
    shutil.copy(os.path.join(REPO, "mod.toml"), os.path.join(tmp, "mod.toml"))
    os.makedirs(os.path.join(tmp, "data"))
    n = game_map.edit(MAP, "test-edit", repo=tmp, folder=folder, save=False)
    check(n > 100, f"{MAP} opened: {n} placements")
    ops = game_map.changes(folder=folder)
    check(not ops["static"] and not ops["dynamic"], f"opened unchanged: no change ({sum(map(len, ops.values()))})")

    scene = bpy.context.scene
    obs = sorted((o for o in scene.objects if "game_hash" in o.keys()), key=lambda o: o["game_hash"])
    moved = next(o for o in obs if o["game_layer"] == "dynamic")
    gone = next(o for o in obs if o["game_layer"] == "dynamic" and o is not moved)
    moved_hash, gone_hash = moved["game_hash"], gone["game_hash"]
    moved.matrix_world = Matrix.Translation((2.0, 0.0, 0.0)) @ moved.matrix_world
    bpy.data.objects.remove(gone, do_unlink=True)
    new = bpy.data.objects.new("TestPot", None)
    new["actor"] = moved["actor"]
    scene.collection.children[0].objects.link(new)
    new.location = (1.0, 2.0, 3.0)
    game_map.place(new, "dynamic")

    path, count = game_map.export(folder=folder)
    with open(path, "rb") as f:
        first = f.read()
    doc = json.loads(first)
    dyn = doc["dynamic"]
    check(count == 3 and not doc["static"], f"three changes, all dynamic ({count}: {[o['op'] for o in dyn]})")
    check([o["op"] for o in dyn] == ["remove", "set", "add"], "a remove, a set and an add, in that order")
    check(dyn[0]["hash"] == gone_hash, "the removed placement by its hash")
    s = dyn[1]
    check(s["hash"] == moved_hash and s["path"] == "Translate", "the moved one's Translate set")
    # (Blender's +x is the game's +x: moved 2 m along it)
    game = game_map._game_map(folder, MAP)[moved_hash]
    check(abs(s["value"][0] - game["position"][0] - 2.0) < 1e-3 and abs(s["value"][1] - game["position"][1]) < 1e-3,
          f"moved 2 m along x ({game['position']} -> {s['value']})")
    a = dyn[2]
    check(a["value"]["Gyaml"] == moved["actor"] and a["value"]["Translate"] == [1.0, 3.0, -2.0],
          f"the new one at Blender (1, 2, 3) = the game's (1, 3, -2) ({a['value']['Translate']})")
    check(new.get("game_hash") == a["hash"], "the new one's hash given to its object")
    game_map.export(folder=folder)
    with open(path, "rb") as f:
        check(f.read() == first, "exported again: byte for byte the same")

    # (opened again from its file: the same edit)
    game_map.edit(MAP, "test-edit", repo=tmp, folder=folder, save=False)
    check(bpy.data.objects.get("TestPot") is not None, "the added one back, by its name")
    check(not any(o.get("game_hash") == gone_hash for o in bpy.context.scene.objects), "the removed one still gone")
    game_map.export(folder=folder)
    with open(path, "rb") as f:
        check(f.read() == first, "opened again and exported: byte for byte the same")

print("game map test:", "FAIL" if failed else "PASS")
sys.exit(1 if failed else 0)
