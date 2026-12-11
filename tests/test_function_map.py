"""scripts/function_map/update_map.py, without the game: what it reads from a native pull request's diff and description
(pr_targets: new or moved sites of this game build, in either TOML form, a hunk's site never named after an earlier
hunk's, entry hooks in .c files, switches naming f_ addresses, description rows; not
locations, other builds, headers, tests or a reworded switch), the rewrite risk (risk_of), the refusal to write into the
checkout, and a whole --demo run (made-up data): map.json's arrays line up, map.html and REPORT.md are written, REPORT.md
says the data is made up, lists the demo's next targets, and its totals per status are the map's.

python -I -B tests/test_function_map.py
"""
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

RUN_ALL_MODULES = ["numpy"]

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts" / "function_map"))
import update_map as um  # noqa: E402

DIFF = """\
diff --git a/game/sites/sites.toml b/game/sites/sites.toml
--- a/game/sites/sites.toml
+++ b/game/sites/sites.toml
@@ -1,3 +1,12 @@
+[[site]]
+name = "demo.kernel"
+builds.0badf00d = { fn = "f_80001000", offset = 0x10 }
+builds.12345678 = { fn = "f_80009000", offset = 0x10 }
+[[site]]
+name = "demo.inner"
+builds.0badf00d = { fn = "f_80002000", within = "f_80001000" }
+[[location]]
+name = "demo.call"
+builds.0badf00d = { fn = "f_8000a000" }
 [[site]]
 name = "demo.moved"
-builds.0badf00d = { fn = "f_8000b000" }
+builds.0badf00d = { fn = "f_8000c000" }
@@ -40,3 +49,3 @@
 offset = 0x20
-builds.0badf00d = { fn = "f_8000e000" }
+builds.0badf00d = { fn = "f_8000f000" }
@@ -60,1 +69,4 @@
+[[site]]
+name = "demo.sub"
+[site.builds.0badf00d]
+fn = "f_80010000"
+++ b/host/demo.c
+ENTRY_HOOK_SYM(memcpy, demo_memcpy)
+++ b/host/demo.h
+ENTRY_HOOK_SYM(strlen, demo_strlen)
+++ b/tests/test_demo.c
+ENTRY_HOOK_SYM(memset, demo_memset)
+++ b/gpu/vk/switches.def
+SW(HOS_NATIVE_DEMO, "rewrites f_80003000 natively")
-SW(HOS_NATIVE_OLD, "f_8000d000 old words")
+SW(HOS_NATIVE_OLD, "f_8000d000 new words")
"""
BODY = """\
The kernels:
| f_80004000 | wired |
- f_80005000 kept unwired: slower than the lift
Prose naming f_80006000 is not a row.
"""


def main():
    got = um.pr_targets(DIFF, BODY, "0badf00ddeadbeef")
    by = {t.get("fn") or t.get("sym"): t for t in got}
    assert set(by) == {"f_80001000", "f_8000c000", "f_8000f000", "f_80010000", "memcpy", "f_80003000", "f_80004000",
                       "f_80005000"}, sorted(by)
    assert by["f_80001000"]["site"] == "demo.kernel" and by["f_8000c000"]["site"] == "demo.moved", got
    assert by["f_8000f000"]["site"] is None and by["f_80010000"]["site"] == "demo.sub", got   # (a hunk resets the name)
    assert by["f_80004000"]["how"] == "described" and by["f_80005000"]["how"] == "described, unwired", got
    # (negative control: the sites of another game build are not this one's)
    assert [t["fn"] for t in um.pr_targets(DIFF, "", "12345678") if t.get("site")] == ["f_80009000"], "another build's sites"
    print("PASS: pr_targets reads sites, entry hooks, switches and description rows, and only this build's sites")

    feat = {k: um.np.zeros(3, dtype=um.np.int64) for k in um.FEATS}
    feat["sync"][1] = 1
    feat["svc"][2] = 1
    feat["fp"][2] = 400
    r = um.risk_of([10, 10, 2000], feat).tolist()
    assert r == [0, 20, 43], r   # (2000 instructions: size 20, 20 % float 8, system calls 15)
    print("PASS: risk_of: a small plain function 0, atomics +20, a big float function with system calls medium:", r)

    with tempfile.TemporaryDirectory() as t:
        o = um.demo()
        um.write(o, Path(t), 0)
        m = json.loads((Path(t) / "map.json").read_text(encoding="utf-8"))
        n = m["meta"]["functions"]
        for k in ("addr", "size", "cpu", "risk", "kind", "ksrc", "lib", "module", "unit", *("f_" + f for f in um.FEATS)):
            assert len(m[k]) == n, (k, len(m[k]), n)
        assert all(0 <= int(i) < n for i in m["status"]), "a status names no function"
        assert (Path(t) / "map.data.js").read_text(encoding="utf-8").startswith("window.MAP={")
        assert (Path(t) / "map.html").read_bytes() == (ROOT / "scripts/function_map/map.html").read_bytes()
        rep = (Path(t) / "REPORT.md").read_text(encoding="utf-8")
        assert "Synthetic demo data" in rep and "Local only" not in rep, rep[:300]
        targets = [s for s in m["status"].values() if s["status"] == "target"]
        listed = rep.split("## Next targets")[1].split("## What the map")[0].count("| yes |")
        assert len(targets) == 10 and listed == 10, (len(targets), listed)
        tot = sum(m["cpu"]) or 1
        for st, row in (("open", r"^\| open \|  \|  \| (\d+) \| [\d.]+ KB \| ([\d.]+) %"),
                        ("done", r"^\| done \| dev-a \| #90001 \| (\d+) \| [\d.]+ KB \| ([\d.]+) %")):
            mine = [int(i) for i, s in m["status"].items() if s["status"] in ((st, "target") if st == "open" else (st,))]
            idx = set(range(n)) - set(int(i) for i in m["status"]) | set(mine) if st == "open" else set(mine)
            got_ = re.search(row, rep, re.M)
            assert got_, (st, rep[:1500])
            want = (len(idx), round(100 * sum(m["cpu"][i] for i in idx) / tot, 2))
            assert (int(got_.group(1)), float(got_.group(2))) == want, (st, got_.groups(), want)
    print("PASS: --demo writes map.json, map.data.js, map.html and REPORT.md: its 10 targets listed, its totals the map's")

    bad = ROOT / "scripts" / "function_map" / "out-in-checkout"
    r = subprocess.run([sys.executable, "-I", str(ROOT / "scripts/function_map/update_map.py"), "--demo", "--out", str(bad)],
                       capture_output=True, text=True)
    assert r.returncode and "inside the checkout" in r.stderr and not bad.exists(), (r.returncode, r.stderr)
    print("PASS: an --out inside the checkout is refused before anything is written")


if __name__ == "__main__":
    main()
