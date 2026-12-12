# scripts/function_map/update_map.py, without the game: what it reads from a native pull request's diff and description
# (pr_targets: new or moved sites of this game build, in either TOML form, a hunk's site never named after an earlier
# hunk's, entry hooks in .c files, switches naming f_ addresses, description rows; not
# locations, other builds, headers, tests or a reworded switch), the rewrite risk (risk_of), the refusal to write into the
# checkout, and a whole --demo run (made-up data): map.json's arrays line up, map.html and REPORT.md are written, REPORT.md
# says the data is made up, lists the demo's next targets, and its totals per status are the map's; and sampled runs read
# through perf.py's reader (read_samples), with made-up maps and samples: time by layer, category, thread and function.
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from tests.py.support import ROOT, load

um = load("scripts/function_map/update_map.py", "update_map")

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


class FunctionMap(unittest.TestCase):
    def test_pr_targets(self):
        # (pr_targets reads sites, entry hooks, switches and description rows, and only this build's sites)
        got = um.pr_targets(DIFF, BODY, "0badf00ddeadbeef")
        by = {t.get("fn") or t.get("sym"): t for t in got}
        assert set(by) == {"f_80001000", "f_8000c000", "f_8000f000", "f_80010000", "memcpy", "f_80003000", "f_80004000",
                           "f_80005000"}, sorted(by)
        assert by["f_80001000"]["site"] == "demo.kernel" and by["f_8000c000"]["site"] == "demo.moved", got
        assert by["f_8000f000"]["site"] is None and by["f_80010000"]["site"] == "demo.sub", got   # (a hunk resets the name)
        assert by["f_80004000"]["how"] == "described" and by["f_80005000"]["how"] == "described, unwired", got
        # (negative control: the sites of another game build are not this one's)
        assert [t["fn"] for t in um.pr_targets(DIFF, "", "12345678") if t.get("site")] == ["f_80009000"], "another build's sites"

    def test_risk_of(self):
        # (risk_of: a small plain function 0, atomics +20, a big float function with system calls medium)

        feat = {k: um.np.zeros(3, dtype=um.np.int64) for k in um.FEATS}
        feat["sync"][1] = 1
        feat["svc"][2] = 1
        feat["fp"][2] = 400
        r = um.risk_of([10, 10, 2000], feat).tolist()
        assert r == [0, 20, 43], r   # (2000 instructions: size 20, 20 % float 8, system calls 15)

    def test_demo_run(self):
        # (--demo writes map.json, map.data.js, map.html and REPORT.md: its 10 targets listed, its totals the map's)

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
            assert m["samples"]["threads"] and m["samples"]["frames"] and m["samples"]["specs"] and "## Measured time: game code" in rep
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

    def test_read_samples(self):
        # (read_samples: each sample in its frame (presents and samples on one clock), the frames sampled whole, by thread, layer and function; frames in a pause of the sampler left out; the run's PC specs without paths)

        # sampled runs through perf.py's own reader and categories, with made-up maps: per layer, category, thread, function
        maps = {"longshot-game.map": ("longshot-game", "0000000140000000", [("f_80001000", "code_hot_1.o"),
                ("nvnQueueSubmit", "host_nvn_native.o"), ("a64_lookup", "a64_rt.o"),
                ("f_180002000", "code_hot_1.o"), ("f_80001000__s0", "code_hot_1.o"), ("f_80001000__s0.cold.1", "lifted_80001000.o")]),
                "longshot_vk.map": ("longshot_vk", "0000000180000000", [("_ZN5mkwvk4drawEi", "vk_vk_draw.o")]),
                "ntdll.dll.map": ("ntdll", "0000000180000000", [("NtWaitForSingleObject", "ntdll.o")])}
        with tempfile.TemporaryDirectory() as t:
            for f, (mod, base, rows) in maps.items():
                (Path(t) / f).write_text(f" {mod}\n\n Preferred load address is {base}\n\n Start Length Name Class\n" + "".join(
                    f" 0001:{k:08x}       {sym:26} {int(base, 16) + 0x1000 * (k + 1):016x}     {obj}\n" for k, (sym, obj) in enumerate(rows)),
                    encoding="utf-8")
            run = Path(t) / "run"
            run.mkdir()
            (run / "all.txt").write_text("\n".join([
                "# t0_ns 100",
                "0 sead::MainThread|longshot-game.exe+1010",                     # f_80001000: game
                "0 Presentation_Thread|longshot_vk.dll+1010",                   # draw_one: render
                "2 sead::MainThread|longshot-game.exe+2010;longshot-game.exe+1010",   # the NVN bridge: the render layer
                "2 Presentation_Thread|amdvlk64.dll+500;longshot_vk.dll+1010",  # the driver
                "4 sead::MainThread|longshot-game.exe+3010",                     # a64_lookup: runtime
                "4 Presentation_Thread|ntdll.dll+1010;longshot_vk.dll+1010",    # waiting: off the CPU
                "4 Sleeper|ntdll.dll+1010",                                     # a thread that only waits
                "# t0_ns 900",                                                  # resumed: its ms start again
                "0 sead::MainThread|longshot-game.exe+6010",                     # f_80001000__s0.cold.1: LLVM's cold part of a mod body
                "0 Worker|longshot-game.exe+4010",                               # f_180002000: the wrapped body of f_80002000
                "2 Worker|longshot-game.exe+5010"]) + "\n", encoding="utf-8")   # f_80001000__s0: a mod's switched-off body
            gaps = []
            S = um.read_samples([str(run)], t, None, {0x80001000: 7, 0x80002000: 9}.get, gaps)
            # (two overloads shown: each keeps its parameters, so their rows stay apart; one name alone loses them, as above)
            ov = Path(t) / "ov"
            (ov / "run").mkdir(parents=True)
            for f in ("longshot-game.map", "ntdll.dll.map"):
                (ov / f).write_bytes((Path(t) / f).read_bytes())
            (ov / "longshot_vk.map").write_text((Path(t) / "longshot_vk.map").read_text(encoding="utf-8")
                                                + " 0001:00000001       _ZN5mkwvk4drawEf           0000000180002000     vk_vk_draw.o\n",
                                                encoding="utf-8")
            (ov / "run" / "all.txt").write_text("0 A|longshot_vk.dll+1010\n0 B|longshot_vk.dll+2010\n", encoding="utf-8")
            O = um.read_samples([str(ov / "run")], ov, None, {}.get, [])
            # (frames: presents at 0.5, 4.5, 8.5 and 13 ms after the sampler's t0, on the same clock; samples every ms or so)
            fr = Path(t) / "fr"
            fr.mkdir()
            (fr / "all.txt").write_text("\n".join([
                "# t0_ns 1000000000",
                "0 sead::MainThread|longshot-game.exe+1010",    # before the first whole frame: left out
                "1 sead::MainThread|longshot-game.exe+1010",    # frame 1 (0.5 to 4.5 ms)
                "2 sead::MainThread|longshot-game.exe+1010",
                "3 sead::MainThread|ntdll.dll+1010",            # waiting: an instant, not on the CPU
                "6 sead::MainThread|longshot-game.exe+1010",    # frame 2 (4.5 to 8.5 ms)
                "7 Worker|longshot-game.exe+4010",              # f_180002000: f_80002000's wrapped body
                "7 Worker|longshot-game.exe+1010",              # another thread named Worker: a pool of 2
                "7 sead::MainThread|ntdll.dll+1010",
                "12 sead::MainThread|longshot-game.exe+1010",   # frame 3 (8.5 to 13 ms)
                "14 sead::MainThread|ntdll.dll+1010",           # after frame 3: the sampler pauses until 30 ms
                "# t0_ns 1030000000",
                "0 sead::MainThread|ntdll.dll+1010",            # in the frame from 20 to 31 ms, which began in the pause: left out
                "3 sead::MainThread|longshot-game.exe+1010",    # frame 31 to 35 ms
                "9 sead::MainThread|ntdll.dll+1010"]) + "\n", encoding="utf-8")   # frame 35 to 39 ms
            (fr / "presents.csv").write_text("frame,return_ns,interval_ns\n" + "".join(
                f"{k},{e},0\n" for k, e in enumerate((1000500000, 1004500000, 1008500000, 1013000000, 1020000000, 1031000000, 1035000000,
                                                        1039000000))), encoding="utf-8")
            (fr / "game.log").write_text("[hos host] longshot 983d4e30d-dirty (source a05a96ee)\n[hos host] boot: 16384 MB of memory, 0 MB of swap\n"
                                         "[hos host] vk: device 0: Test GPU, Vulkan 1.3, driver 0x1, type 2, id 1:2\n"
                                         "[hos host] vk: device 1: Chosen GPU, Vulkan 1.3, driver 0x2, type 1, id 3:4\n"
                                         "[hos host] vk: Chosen GPU, Vulkan 1.3, driver 0x2; mesh shaders 0\n"
                                         "[hos host] report: cpu Test CPU (4 threads), 8 GB\n[hos host] report: os Test OS 1\n", encoding="utf-8")
            P = um.read_samples([str(fr)], t, None, {0x80001000: 7, 0x80002000: 9}.get, [])
        lay = {}
        for c, l, v, top in S["cats"]:
            lay[l] = lay.get(l, 0) + v
        assert S["instants"] == 5 and lay == {"game": 80.0, "render": 40.0, "runtime": 20.0, "driver": 20.0}, (S["instants"], lay)
        assert ["os/nvn-bridge", "render", 20.0, [["nvnQueueSubmit", 20.0, -1]]] in S["cats"], S["cats"]
        assert S["fn"] == {"7": 60.0, "9": 20.0}, S["fn"]
        th = {x["name"]: x for x in S["threads"]}
        assert th["Presentation_Thread"]["cpu"] == 40.0 and th["Presentation_Thread"]["busy"] == 66.7, th["Presentation_Thread"]
        assert th["sead::MainThread"]["lay"] == {"game": 40.0, "render": 20.0, "runtime": 20.0}, th["sead::MainThread"]
        assert th["sead::MainThread"]["fns"] == {"7": 40.0} and th["Worker"]["fns"] == {"9": 20.0, "7": 20.0}, th
        assert th["Sleeper"]["cpu"] == 0 and th["Sleeper"]["busy"] == 0, th["Sleeper"]
        assert ["f_80002000", "game/lifted", 20.0, 9] in th["Worker"]["top"], th["Worker"]["top"]   # (the wrapped body, by its function)
        assert not gaps, gaps
        # (a C++ name shown demangled, without its parameters, when a demangler is on this PC; as it is without one)
        shown = "mkwvk::draw" if sys.modules["profiling.symbols"].demangler() else "_ZN5mkwvk4drawEi"
        assert ["render/draw-translation", "render", 20.0, [[shown, 20.0, -1]]] in S["cats"], S["cats"]
        both = sorted(k for c in O["cats"] for k, _, _ in c[3])
        assert both == (["mkwvk::draw(float)", "mkwvk::draw(int)"] if shown != "_ZN5mkwvk4drawEi" else ["_ZN5mkwvk4drawEf", "_ZN5mkwvk4drawEi"]), both
        F = P["frames"][0]
        assert (F["end"], F["ms"], F["inst"]) == ([4.0, 8.0, 12.5, 34.5, 38.5], [4.0, 4.0, 4.5, 4.0, 4.0], [3, 2, 1, 1, 1]), F
        assert F["threads"] == [["sead::MainThread", 1, [2, 1, 1, 1, 0]], ["Worker", 2, [0, 2, 0, 0, 0]]], F["threads"]
        assert F["lay"] == {"game": [2, 3, 1, 1, 0]} and F["keys"] == [["f_80001000", 7], ["f_80002000", 9]], (F["lay"], F["keys"])
        assert F["fns"] == [[[0, 2]], [[0, 2], [1, 1]], [[0, 1]], [[0, 1]], []], F["fns"]
        # (two threads named Worker sampled in one instant: a pool of 2, its time per thread)
        pw = {x["name"]: x for x in P["threads"]}["Worker"]
        assert pw["pool"] and pw["n"] == 2 and abs(pw["cpu"] - 200 / P["instants"]) < 1e-3, pw
        sp = P["specs"]
        # (the run's own CPU and OS, from its log: a map made on another PC from these runs names their machine, not its own)
        assert sp["gpu"] == "Chosen GPU" and sp["ram_mb"] == "16384" and sp["cpu"] == "Test CPU (4 threads)" and sp["os"] == "Test OS 1"
        assert sp["version"] == "983d4e30d-dirty (source a05a96ee)", sp   # (an untagged build's commit, with local changes)
        assert not any(t in str(v) for v in sp.values()), sp   # (no paths of this PC)
        # (a pool of 1 in one run and 2 in another, as long, every worker always busy: saturated, not 75 %)
        th = [{"name": "WorkerN", "pool": True, "n": 2, "w": 1.5, "serial": False, "cpu": 150.0, "busy": 100.0, "waits": []}]
        assert um.limit_of(None, None, th)["kind"] == "pool", um.limit_of(None, None, th)
        rep = um.measured(S)
        assert "## Measured time by thread" in rep and "| render | 40.00 |" in rep and "| layer |" in rep and "| Sleeper | 0.00 |" in rep, rep

    def test_out_inside_the_checkout_is_refused(self):
        # (an --out inside the checkout is refused before anything is written)
        bad = ROOT / "scripts" / "function_map" / "out-in-checkout"
        r = subprocess.run([sys.executable, "-I", str(ROOT / "scripts/function_map/update_map.py"), "--demo", "--out", str(bad)],
                           capture_output=True, text=True)
        assert r.returncode and "inside the checkout" in r.stderr and not bad.exists(), (r.returncode, r.stderr)
