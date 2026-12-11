"""A character of the game's taken from mod catalog's files (game/mods/campaign-npcs/tools/take.py), over a made-up catalog (a
village with a character placed once, an anchor linked to it, a rail it walks; its schedule: a default of a place and a
walk, a story state under a flag; a second character placed twice): npc.json takes it at its placement and nothing
else; game-day.json holds its schedules as day rows and carries the catalog's notice; a character placed twice wants
its placement named; one the map does not place is refused; npc.json is not written over.

Run: python3 -I game/mods/campaign-npcs/test/test_take.py (in test/: it never ships with the mod)
It prints PASS or FAIL lines and exits 1 on a failure.
"""

import json
import os
import subprocess
import sys
import tempfile

TAKE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "tools", "take.py")
# (the catalog's notice, written in two parts: whole, it would make this file one `mod check` refuses as the game's)
NOTICE = "longshot mod data: made on this PC" + " from the player's own game (its names and texts). Keep it on this PC."
failed = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what)
    if not ok:
        failed.append(what)


def write(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f)


def catalog(root):
    """The made-up catalog: mod catalog --maps TestVillage_Child's files, as it writes them."""
    placed = lambda actor, h, at, rot=0.0, links=(), rails=(): {  # noqa: E731
        "actor": actor, "hash": h, "layer": "static", "position": at, "rotate": [0.0, rot, 0.0], "scale": [1.0, 1.0, 1.0],
        "links": [{"to": t, "name": "Reference"} for t in links], "rails": list(rails),
    }
    write(os.path.join(root, "game", "maps", "TestVillage_Child.json"), {
        "notice": NOTICE,
        "placements": [
            placed("Npc_Test_Carpenter", "0x00000000000000a1", [1.0, 0.0, 2.0], 1.5708, links=["0x00000000000000b1"], rails=["0x00000000000000c1"]),
            placed("AnchorAction1", "0x00000000000000b1", [5.0, 0.0, 6.0], 3.14159),
            placed("Npc_Test_Twin", "0x00000000000000e1", [0.0, 0.0, 0.0]),
            placed("Npc_Test_Twin", "0x00000000000000e2", [9.0, 0.0, 9.0]),
        ],
        "rails": [{"hash": "0x00000000000000c1", "layer": "static", "closed": True, "points": [[0, 0, 0], [4, 0, 0], [4, 0, 4]]}],
    })
    write(os.path.join(root, "game", "characters", "Npc_Test_Carpenter.json"), {
        "notice": NOTICE,
        "actor": "Npc_Test_Carpenter",
        "file": "Component/AIScheduleParam/Npc_Test_Carpenter.game__component__AIScheduleParam.bgyml",
        "shares": ["Npc_Test_Carpenter", "Npc_Test_Carpenter_Later"],
        "schedules": [
            {"state": "default", "condition": None, "reverse": False,
             "rows": [{"division": "Free", "kind": "Wander1", "start": "18:00", "arrival": None},
                      {"division": "Free", "kind": "Action1", "start": "6:30", "arrival": "Act_Test"}],
             "events": [{"type": "OnPlayerTalk", "row": "Npc_Test_Carpenter_D_T"}]},
            {"state": 0, "condition": "Test_StoryStep", "reverse": True,
             "rows": [{"division": "Always", "kind": None, "start": None, "arrival": None}],
             "events": [{"type": "OnPlayerTalk", "row": "Npc_Test_Carpenter_Story"}]},
        ],
    })


def take(cwd, *args):
    r = subprocess.run([sys.executable, "-I", TAKE, *args], cwd=cwd, capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


with tempfile.TemporaryDirectory() as tmp:
    cat = os.path.join(tmp, "catalog")
    catalog(cat)
    camp = os.path.join(tmp, "campaign")
    os.makedirs(camp)
    code, out = take(camp, "Npc_Test_Carpenter", "--map", "TestVillage_Child", "--catalog", cat)
    check(code == 0, f"the carpenter is taken ({out.strip()})")
    folder = os.path.join(camp, "data", "npcs", "test-carpenter")
    with open(os.path.join(folder, "npc.json"), encoding="utf-8") as f:
        npc = json.load(f)
    check(npc == {"format": "npc/3", "id": "test-carpenter", "takes": {"actor": "Npc_Test_Carpenter", "map": "TestVillage", "placement": "00000000000000a1"}, "age": "child"},
          f"npc.json takes him where he stands, and nothing else: {npc}")
    with open(os.path.join(folder, "game-day.json"), encoding="utf-8") as f:
        day = json.load(f)
    check(day["notice"] == NOTICE, "game-day.json carries the catalog's notice (mod check refuses the folder while it is there)")
    check(day["shares"] == ["Npc_Test_Carpenter_Later"], "the actor sharing his schedule file is named")
    d = day["schedules"][0]
    check(d["day"] == [{"at": "6:30", "go": [5.0, 0.0, 6.0], "face": 180, "animation": "Act_Test"}, {"at": "18:00", "walk": [[0, 0, 0], [4, 0, 0], [4, 0, 4]], "closed": True}],
          f"his default day: his anchor's place and turn, then his rail, in the order of the hours: {d['day']}")
    check(d["events"] == [{"type": "OnPlayerTalk", "row": "Npc_Test_Carpenter_D_T"}], "the events it starts")
    s = day["schedules"][1]
    check((s["state"], s["condition"], s.get("reverse"), s["day"]) == (0, "Test_StoryStep", True, [{"go": [1.0, 0.0, 2.0], "face": 90}]),
          f"the story state: standing where he is placed: {s}")
    code, out = take(camp, "Npc_Test_Carpenter", "--map", "TestVillage_Child", "--catalog", cat)
    check(code != 0 and "is there already" in out, "npc.json is not written over")
    code, out = take(camp, "Npc_Test_Twin", "--map", "TestVillage_Child", "--catalog", cat)
    check(code != 0 and "2 times" in out and "0x00000000000000e2" in out, "placed twice: the placement wants naming, both listed")
    code, out = take(camp, "Npc_Test_Twin", "--map", "TestVillage_Child", "--catalog", cat, "--placement", "e2", "--id", "twin")
    with open(os.path.join(camp, "data", "npcs", "twin", "npc.json"), encoding="utf-8") as f:
        check(code == 0 and json.load(f)["takes"]["placement"] == "00000000000000e2", "named: that placement")
    check("no character Npc_Test_Twin" in out, f"a character with no schedule in the catalog: npc.json written, said so ({out.strip()})")
    code, out = take(camp, "Npc_Test_Nobody", "--map", "TestVillage_Child", "--catalog", cat)
    check(code != 0 and "places no Npc_Test_Nobody" in out, "a character the map does not place is refused")

print(f"{'FAIL' if failed else 'PASS'}: {len(failed)} failed")
sys.exit(1 if failed else 0)
