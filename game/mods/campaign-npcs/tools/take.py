#!/usr/bin/env python3
"""A starting file for one of the game's characters, taken where it stands (npc/3's `takes`: docs/npc.md).

From the catalog `Longshot.exe mod catalog --maps <map>` made of the player's own game (its `game/maps/<map>.json`
and `game/characters/<actor>.json`), it writes:

- `data/npcs/<id>/npc.json`: `takes` (the actor, the map, its placement) and `age`. As it is, it changes nothing of
  the character: add a `name`, a `day`, or a `dialog.json` beside it, and that part is yours.
- `data/npcs/<id>/game-day.json`: the game's own day of the character, each of its schedules (the default, then each
  story state's, with its condition flag) as `day` rows (`at`, `go` from its anchor's place and turn, `walk` from its
  rail, `animation` from its arrival animation), and the events it starts. A reference to copy rows from into the
  NPC's `day`: the mod never reads it. It is made of the player's own game, so it carries the catalog's notice: keep
  it out of git (`game-day.json` in the campaign's `.gitignore`), and `mod check` and `mod pack` refuse the folder
  while it is there: copy what you need, then delete it (or write it elsewhere: `--day-out`).

    python3 -I game/mods/campaign-npcs/tools/take.py Npc_Hylia_012_Child --map KakarikoVillage_Child --catalog <catalog folder>
    python3 -I game/mods/campaign-npcs/tools/take.py <actor> --map <map> --placement 0x87fa... --id carpenter-boss

The catalog folder is `mod catalog`'s `--out` (by default the builder's cache: `<cache>/catalog/<mod id>`, which
`mod catalog` prints). Run it from the campaign's root, or name the data folder (`--data`). Nothing of the game is
written into `npc.json`: its names and the placement's id only."""
import argparse
import json
import math
import os
import re
import subprocess
import sys

ID = re.compile(r"^[a-z][a-z0-9]*(-[a-z0-9]+)*$")
AGES = {"Child": "child", "Adult": "adult"}


def fail(msg):
    sys.exit(f"take.py: {msg}")


def load(path, what):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        fail(f"{path}: no {what} (run `Longshot.exe mod catalog --maps <map>` first, its folder as --catalog)")
    except json.JSONDecodeError as e:
        fail(f"{path}: {e}")


def split_map(map_file, age):
    """The game map's name and the age its file is (`KakarikoVillage_Child` -> KakarikoVillage, child)."""
    for suffix, a in AGES.items():
        m = re.match(rf"^(.+)_{suffix}(_.+)?$", map_file)
        if m:
            return m.group(1), a
    if not age:
        fail(f"{map_file} is one file for both ages: say which with --age child|adult")
    return map_file, age


def npc_id(actor):
    """An NPC id from the actor's name: `Npc_Hylia_012_Child` -> `hylia-012-child` (20 characters at most)."""
    s = re.sub(r"^npc-", "", re.sub(r"[^a-z0-9]+", "-", actor.lower())).strip("-")
    s = s[:20].rstrip("-")
    if not s or not s[0].isalpha():
        s = ("n-" + s)[:20].rstrip("-")
    return s


def hour_of(start):
    h, m = start.split(":")
    return int(h) + int(m) / 60


def degrees(rotate):
    """A placement's turn about y, in whole degrees (the data's `face`)."""
    return round(math.degrees(rotate[1])) % 360


def r2(p):
    return [round(x, 2) for x in p]


def day_rows(schedule, placement, places, rails):
    """One of the character's schedules as `day` rows, in the order of the hours."""
    rows = []
    for r in schedule["rows"]:
        kind = r.get("kind") or ""
        row = {}
        if r.get("start") is not None and r.get("division") != "Always":
            row["at"] = r["start"]
        m = re.match(r"^(Action|Wander)(\d+)$", kind)
        if not kind:
            # (no kind: it stands where it is placed)
            row["go"] = r2(placement["position"])
            row["face"] = degrees(placement["rotate"])
        elif m and m.group(1) == "Action":
            anchor = places.get(int(m.group(2)))
            if anchor is None:
                row["x-not-found"] = f"{kind}: no AnchorAction{m.group(2)} linked to this placement"
            else:
                row["go"] = r2(anchor["position"])
                row["face"] = degrees(anchor["rotate"])
        elif m:
            n = int(m.group(2))
            rail = rails[n - 1] if n - 1 < len(rails) else None
            if rail is None:
                row["x-not-found"] = f"{kind}: no rail {n} on this placement"
            else:
                row["walk"] = [r2(p) for p in rail["points"]]
                if rail["closed"]:
                    row["closed"] = True
        else:
            row["x-kind"] = f"{kind}: a kind of the game's the npcs mod does not say (it stays the game's)"
        if r.get("arrival") and "go" in row:
            row["animation"] = r["arrival"]
        if r.get("division") in ("Noon", "Night"):
            row["x-division"] = r["division"]
        rows.append(row)
    rows.sort(key=lambda x: hour_of(x["at"]) if "at" in x else -1)
    return rows


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("actor", help="the character's actor (Npc_Hylia_012_Child)")
    ap.add_argument("--map", required=True, help="the map's file as mod catalog names it (KakarikoVillage_Child)")
    ap.add_argument("--catalog", required=True, help="mod catalog's folder (its index.json, game/maps, game/characters)")
    ap.add_argument("--placement", help="its placement's id, when the map places the actor more than once")
    ap.add_argument("--id", help="the NPC's id (its folder's name); by default made from the actor's name")
    ap.add_argument("--age", choices=["child", "adult"], help="for a map with one file for both ages")
    ap.add_argument("--data", default="data", help="the campaign's data folder (default: data)")
    ap.add_argument("--day-out", help="where game-day.json goes (default: beside npc.json)")
    ap.add_argument("--force", action="store_true", help="write over an npc.json already there")
    a = ap.parse_args()

    maps = load(os.path.join(a.catalog, "game", "maps", f"{a.map}.json"), f"map {a.map} in the catalog")
    mine = [p for p in maps["placements"] if p["actor"] == a.actor]
    if a.placement:
        want = "0x" + a.placement.lower().removeprefix("0x").rjust(16, "0")
        mine = [p for p in mine if p.get("hash") == want]
    if not mine:
        fail(f"{a.map} places no {a.actor}{' with that placement' if a.placement else ''}")
    if len(mine) > 1:
        where = ", ".join(f"{p['hash']} at {r2(p['position'])}" for p in mine)
        fail(f"{a.map} places {a.actor} {len(mine)} times: name one with --placement ({where})")
    placement = mine[0]
    if not placement.get("hash"):
        fail(f"{a.actor}'s placement in {a.map} has no id: it cannot be taken")
    game_map, age = split_map(a.map, a.age)
    nid = a.id or npc_id(a.actor)
    if not ID.match(nid) or len(nid) > 20:
        fail(f'--id "{nid}": lower-case words with "-", 20 characters at most')

    folder = os.path.join(a.data, "npcs", nid)
    npc_file = os.path.join(folder, "npc.json")
    if os.path.exists(npc_file) and not a.force:
        fail(f"{npc_file} is there already (--force to write over it)")
    npc = {
        "format": "npc/3",
        "id": nid,
        "takes": {"actor": a.actor, "map": game_map, "placement": placement["hash"].removeprefix("0x")},
        "age": age,
    }
    os.makedirs(folder, exist_ok=True)
    with open(npc_file, "w", encoding="utf-8") as f:
        f.write(json.dumps(npc, indent=2) + "\n")
    print(f"wrote {npc_file}: {a.actor} taken where it stands; it changes nothing until a field is added")

    char_file = os.path.join(a.catalog, "game", "characters", f"{a.actor}.json")
    if not os.path.exists(char_file):
        print(f"no character {a.actor} in the catalog ({char_file}): no game-day.json (it has no schedule file of its own, or the catalog is older than its characters: run mod catalog again)")
        return
    character = load(char_file, f"character {a.actor} in the catalog")
    by_hash = {p["hash"]: p for p in maps["placements"] if p.get("hash")}
    places = {}
    for link in placement.get("links", []):
        p = by_hash.get(link["to"])
        m = re.match(r"^AnchorAction(\d+)$", p["actor"]) if p else None
        if m:
            places[int(m.group(1))] = p
    rails_by_hash = {r["hash"]: r for r in maps.get("rails", [])}
    rails = [rails_by_hash[h] for h in placement.get("rails", []) if h in rails_by_hash]
    days = []
    for s in character["schedules"]:
        days.append({
            "state": s["state"],
            "condition": s["condition"],
            **({"reverse": True} if s.get("reverse") else {}),
            "day": day_rows(s, placement, places, rails),
            "events": s["events"],
        })
    shared = [x for x in character.get("shares", []) if x != a.actor]
    doc = {
        "notice": character["notice"],
        "x-about": "The game's own day of the character, read from your game by mod catalog: a reference to copy rows from "
        "into npc.json's day (all of them: its whole day is then yours). The mod never reads this file.",
        "actor": a.actor,
        "map": game_map,
        "age": age,
        **({"shares": shared} if shared else {}),
        "schedules": days,
    }
    day_file = a.day_out or os.path.join(folder, "game-day.json")
    with open(day_file, "w", encoding="utf-8") as f:
        f.write(json.dumps(doc, indent=2) + "\n")
    print(f"wrote {day_file}: its {len(days)} schedules as day rows (made of your game: never commit it; mod check refuses the folder while it is there)")
    if shared:
        print(f"note: {', '.join(shared)} share{'s' if len(shared) == 1 else ''} its schedule file: a day or a talk given to it is theirs too")
    try:
        ignored = subprocess.run(["git", "check-ignore", "-q", day_file], capture_output=True).returncode == 0
        tracked_repo = subprocess.run(["git", "rev-parse", "--git-dir"], capture_output=True).returncode == 0
        if tracked_repo and not ignored:
            print(f"warning: {day_file} is not ignored by git: add `game-day.json` to your .gitignore", file=sys.stderr)
    except OSError:
        pass


if __name__ == "__main__":
    main()
