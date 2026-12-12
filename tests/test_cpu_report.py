"""scripts/perf.py cpu on a synthetic capture: linker maps in lld's format, an all-thread sample file and load.json, no game.
Checks the owner and self views (a driver leaf under the renderer is charged to the renderer in the owner view), the guest
subsystem map, blocked samples left out of CPU time (the driver's wait on a GPU fence from the CPU among them, a submit
beside it left as CPU time), the per-thread table, unclassified symbols listed, and the categories' own rule order; with
a broken variant: a rule set where nothing matches must leave everything unclassified. The game's module under the
name builds give it now, longshot-game.exe, is the game's by the same rules as an older capture's longshot.exe, and
game/crates/hos-sync's functions in it are os/sync; with a broken variant: the older name alone must fail. A Linux capture
(a Steam Deck's): ELF maps name longshot (the game's module there) and longshot_vk.so, glibc is named from an nm -D listing,
and its futex entries are waits while memcpy is CPU time; without the listing a glibc leaf waits only under a wait of ours.

    python -I -B tests/test_cpu_report.py
"""
import importlib, json, re, shutil, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "perf.py"
PACKAGE = ROOT / "scripts" / "profiling"

EXE_MAP = """ longshot

 Preferred load address is 0000000140000000

 Start         Length     Name                   Class
 0001:00000000 00100000H .text                   CODE
 0001:00000000       f_80001000                 0000000140001000     code_hot_1.o
 0001:00001000       f_80900000                 0000000140002000     code_010.o
 0001:00002000       imp__ZN2nn2os9LockMutexEPNS0_9MutexTypeE 0000000140003000     host_nn_os_sync.o
 0001:00003000       a64_lookup                 0000000140004000     a64_rt.o
 0001:00004000       brand_new_function         0000000140005000     host_brand_new_file.o
 0001:00005000       mystery                    0000000140006000     zz_unknown.o
"""
# (the game's module as builds name it now: hos-sync's code is in the game's Rust library, under no host_ object)
# (ld.lld's maps of a Linux build (-Map): VMA LMA Size Align Out In Symbol; an output section at no indent, an input object
# at 8, a symbol at 16; position-independent: offsets from the first segment's page, which the first row is in (as
# host/posix/prof.c's module base, dladdr's dli_fbase). The renderer's objects come from LTO, as longshot_vk.so.lto.<object>)
ELF_GAME_MAP = """             VMA              LMA     Size Align Out     In      Symbol
              2e0              2e0       1c     1 .interp
             1000             1000     3000    16 .text
             1000             1000      800    16         /b/lifted/code_hot_1.o:(.text.f_80001000)
             1000             1000      800     1                 f_80001000
             2000             2000      800    16         /b/host/hos_thread.o:(.text)
             2000             2000      800     1                 hos_cv_sleep
             2800             2800      400     1                 hos_posix_wake_atomic32
             2c00             2c00      400     1                 futex_wait
             3000             3000      400     1                 RwLock::wake_writer_or_readers
             4000             4000       40    16 .plt
             9000             9000      100    16 .data
             9000             9000      100     1                 not_code
"""
ELF_VK_MAP = """             VMA              LMA     Size Align Out     In      Symbol
             1000             1000     2000    16 .text
             1000             1000     2000    16         longshot_vk.so.lto.vk_vk_draw.o:(.text._ZN5mkwvk4drawEv)
             1000             1000     1000     1                 _ZN5mkwvk4drawEv
             2000             2000     1000     1                 _ZN5mkwvk5otherEv
"""   # (its first row a page in: a segment of headers alone before it, the image's base still 0)
GAME_MAP = """ longshot-game

 Preferred load address is 0000000140000000

 Start         Length     Name                   Class
 0001:00000000 00100000H .text                   CODE
 0001:00000000       hos_sync_mutex_lock        0000000140001000     longshot_game_rs.o
 0001:00001000       _ZN8hos_sync4prim10mutex_lock17h0123456789abcdefE 0000000140002000     longshot_game_rs.o
 0001:00002000       f_80001000                 0000000140003000     code_hot_1.o
 0001:00003000       f_80002000.p2              0000000140004000     lifted_hot_80002000.o
 0001:00004000       site_call                  0000000140005000     lift_a64_rt.o
 0001:00005000       f_80003000__s1.cold.1      0000000140006000     zz_moved.o
 0001:00006000       blk_entry                  0000000140007000     lifted_cold_80004000.o
 0001:00007000       lifter.fp.add.f32.f32.i64  0000000140008000     lifted_hot_80002000.o
 0001:00008000       f_180005000.p1             0000000140009000     lifted_hot_80005000.o
"""
# (the Rust builder's objects: a hot function's piece, the indirect-call helper of its runtime, a mod body's cold part by its name alone,
# a lifted unit's symbol by its object alone, a float helper emitted into a lifted unit)
PIECE_SAMPLES = ["0 sead::MainThread|longshot-game.exe+4010", "2 sead::MainThread|longshot-game.exe+5010",
                 "4 sead::MainThread|longshot-game.exe+6010", "6 sead::MainThread|longshot-game.exe+7010",
                 "8 sead::MainThread|longshot-game.exe+8010"]
GAME_SAMPLES = ["0 sead::MainThread|longshot-game.exe+1010", "2 sead::MainThread|longshot-game.exe+2010",
                "4 sead::MainThread|longshot-game.exe+3010", "6 sead::MainThread|longshot-game.exe+3010"]
VK_MAP = """ longshot_vk

 Preferred load address is 0000000180000000

 Start         Length     Name                   Class
 0001:00000000 00100000H .text                   CODE
 0001:00000000       draw_one                   0000000180001000     vk_vk_draw.o
 0001:00001000       take_capture               0000000180002000     vk_vk_memory.o
"""
# (one line a thread an instant: "<ms> <thread>|<leaf>;...;<root>", module+offset; offsets are relative to the image base)
SAMPLES = [
    "0 sead::MainThread|longshot.exe+1010;longshot.exe+2020",         # f_80001000 (game: core), under f_80900000
    "0 Presentation_Thread|amdvlk64.dll+500;longshot_vk.dll+1010",    # driver leaf, owner draw_one (render)
    "2 sead::MainThread|longshot.exe+3010;longshot.exe+1010",         # LockMutex (os/sync), called from game
    "2 Presentation_Thread|longshot_vk.dll+2010",                     # take_capture (render/capture)
    "4 sead::MainThread|longshot.exe+1010",                           # game again
    "4 Presentation_Thread|longshot_vk.dll+1010",                     # draw_one
    "4 BaseProcExecutor3|longshot.exe+6010;longshot.exe+2020",        # zz_unknown.o: unclassified
    "6 sead::MainThread|longshot.exe+4010;longshot.exe+1010",         # a64_lookup: runtime/indirect-calls
    "6 Presentation_Thread|ntdll.dll+1010;longshot_vk.dll+1010",      # blocked in a wait: not CPU time
    # (the driver's wait on a GPU fence from the CPU, under vkWaitSemaphores / vkWaitForFences: blocked, not CPU time; the
    # submit beside it does work: CPU time, system/other)
    "0 GpuWaiter|win32u.dll+1010;longshot_vk.dll+2010",              # NtGdiDdDDIWaitForSynchronizationObjectFromCpu
    "2 GpuWaiter|win32u.dll+2010",                                    # NtGdiDdDDISubmitCommandToHwQueue
]
NTDLL_MAP = """ ntdll

 Preferred load address is 0000000180000000

 Start         Length     Name                   Class
 0001:00000000       NtWaitForSingleObject      0000000180001000     ntdll.o
"""
WIN32U_MAP = """ win32u

 Preferred load address is 0000000180000000

 Start         Length     Name                   Class
 0001:00000000       NtGdiDdDDIWaitForSynchronizationObjectFromCpu 0000000180001000     win32u.o
 0001:00001000       NtGdiDdDDISubmitCommandToHwQueue 0000000180002000     win32u.o
"""
CANDIDATES = {"candidates": [{"id": "t", "title": "Test draw", "match": "^draw_one$", "what": "w", "fix": "f", "gain": [0.5, 0.5],
                              "risk": "r", "evidence": "e"}], "game_own": []}


def run(tmp, cats_text=None, extra=(), candidates=None, guest=True, samples=None):
    maps, rundir = tmp / "maps", tmp / "run1"
    maps.mkdir(exist_ok=True)
    rundir.mkdir(exist_ok=True)
    (maps / "longshot.map").write_text(EXE_MAP, encoding="utf-8")
    (maps / "longshot-game.map").write_text(GAME_MAP, encoding="utf-8")
    (maps / "longshot_vk.map").write_text(VK_MAP, encoding="utf-8")
    (maps / "ntdll.dll.map").write_text(NTDLL_MAP, encoding="utf-8")
    (maps / "win32u.dll.map").write_text(WIN32U_MAP, encoding="utf-8")
    (rundir / "all.txt").write_text("\n".join(samples or SAMPLES) + "\n", encoding="utf-8")
    # (a copy of the tool and its package, whose categories and data files the test replaces; the package's sample file
    # reader reads both sample formats: #1279)
    scripts = tmp / "scripts"
    shutil.rmtree(scripts, ignore_errors=True)
    shutil.copytree(PACKAGE, scripts / "profiling", ignore=shutil.ignore_patterns("__pycache__"))
    shutil.copyfile(SCRIPT, scripts / "perf.py")
    if cats_text is not None:
        (scripts / "profiling" / "cpu_categories.py").write_text(cats_text, encoding="utf-8")
    # (a local guest map, as a developer would pass it; without it lifted code must be one row)
    (tmp / "guest_map.py").write_text("GUEST_MAP = [(0x80000000, 0x80800000, 'main', 'core', 'test'), "
                                      "(0x80800000, 0x81000000, 'main', 'actors', 'test')]\n", encoding="utf-8")
    if guest:
        extra = ("--guest-map", str(tmp / "guest_map.py")) + tuple(extra)
    (scripts / "profiling" / "cpu_functions.json").write_text(json.dumps({"draw_one": {"does": "translates one draw"}}),
                                                               encoding="utf-8")
    (scripts / "profiling" / "cpu_candidates.json").write_text(json.dumps(candidates or CANDIDATES), encoding="utf-8")
    out = tmp / "report.md"
    r = subprocess.run([sys.executable, "-I", "-B", str(scripts / "perf.py"), "cpu", str(rundir), "--maps", str(maps), "--out",
                        str(out), "--fps", "50", "--csv", str(tmp / "csv"), *extra], capture_output=True, text=True, timeout=120)
    if r.returncode:
        raise SystemExit("perf.py cpu failed:\n" + r.stdout + r.stderr)
    return out.read_text(encoding="utf-8")


def row(md, label):
    for line in md.splitlines():
        if line.startswith("| ") and label in line.split("|")[1]:
            return line
    return None


def main():
    failures = []
    with tempfile.TemporaryDirectory(prefix="cpu-report-") as t:
        md = run(Path(t))
        # 4 instants; on-CPU samples: game 2 (core) + LockMutex 1 + runtime 1 + render 3 + unclassified 1
        expect = {"game/main/core": "50.0", "os/sync": "25.0", "runtime/indirect-calls": "25.0", "render/draw-translation": "50.0",
                  "render/capture": "25.0", "unclassified": "25.0"}
        owner = md.split("## By category: who executes it")[0]
        for cat, pct in expect.items():
            r = row(owner, cat)
            if not r or (" %s " % pct) not in r and ("**%s**" % pct) not in r:
                failures.append("owner view: %s should be %s%% of a core: %s" % (cat, pct, r))
        selfv = md.split("## By category: who executes it")[1].split("## Threads")[0]
        if not row(selfv, "**driver**"):
            failures.append("self view: the driver leaf should be its own category")
        if row(owner, "**driver**"):
            failures.append("owner view: the driver leaf should be charged to the renderer, not to driver")
        if "translates one draw" not in md:
            failures.append("the function description was not merged")
        if "zz_unknown.o" not in md.split("## Unclassified")[-1]:
            failures.append("the unclassified symbol was not listed")
        th = row(md.split("## Threads")[1], "Presentation_Thread")
        if not th or "| 75.0 | 15.00 |" not in th:   # (75 % of a core at 50 fps is 15 ms a frame)
            failures.append("thread table: the Presentation_Thread should be on the CPU 75%% of the time: %s" % th)
        # (ms a frame = % of a core x 10 / fps: render 75 % at 50 fps is 15 ms, draw translation 50 % is 10 ms)
        if "**15.00**" not in (row(owner, "**render**") or "") or "| 10.00 |" not in (row(owner, "render/draw-translation") or ""):
            failures.append("ms a frame should follow --fps: %s / %s" % (row(owner, "**render**"), row(owner, "render/draw-translation")))
        # (the blocked sample is not CPU time, and is listed where the thread waits)
        blocked = [l for l in md.split("## Blocked")[-1].splitlines() if l.startswith("| Presentation_Thread")]
        if not blocked or "`draw_one`" not in blocked[0]:
            failures.append("the blocked sample should be listed under Blocked, under the function that waits: %s" % blocked)
        # (the GPU fence wait is blocked under the function that waits, not CPU time: GpuWaiter is on the CPU for its
        # submit only, 1 of 4 instants, 25 % of a core, 5 ms a frame at 50 fps; control: the submit is still CPU time)
        fence = [l for l in md.split("## Blocked")[-1].splitlines() if l.startswith("| GpuWaiter")]
        if not fence or "`take_capture`" not in fence[0]:
            failures.append("the GPU fence wait should be listed under Blocked, under the function that waits: %s" % fence)
        waiter = row(md.split("## Threads")[1], "GpuWaiter")
        if not waiter or "| 25.0 | 5.00 |" not in waiter:
            failures.append("thread table: GpuWaiter should be on the CPU for its submit only (25%% of a core), "
                            "its GPU fence wait not CPU time: %s" % waiter)
        # (a candidate is priced from the samples with its function in the stack: draw_one in 2 of 4 instants; at 50 fps
        # 50 % of a core is 10 ms a frame, the gain half of it; control: a match nothing has costs nothing)
        def cand_row(text):
            return next((l for l in text.split("## What could be")[-1].splitlines() if "**Test draw**" in l), None)
        cand = cand_row(md)
        if not cand or "| 50.0 (10.00) |" not in cand or "| 5.00 to 5.00 |" not in cand:
            failures.append("candidate pricing: %s" % cand)
        none = dict(CANDIDATES, candidates=[dict(CANDIDATES["candidates"][0], match="^nothing$")])
        cand0 = cand_row(run(Path(t), candidates=none))
        if not cand0 or "| 0.0 (0.00) |" not in cand0:
            failures.append("CONTROL: a candidate matching nothing should cost nothing: %s" % cand0)
        # (broken variant: rules that match nothing must leave everything unclassified)
        cats = (PACKAGE / "cpu_categories.py").read_text(encoding="utf-8")
        broken = cats.replace("RULES = [", "RULES = [] and [", 1)
        md2 = run(Path(t), broken)
        if not row(md2.split("## By category: who executes it")[0], "**unclassified**") or row(md2, "os/sync"):
            failures.append("CONTROL: with no rules, everything should be unclassified")
        # (the game's module under its name now, longshot-game.exe: the ffi's function and a function of the crate's
        # are os/sync, the lifted code the game's, nothing unclassified; broken variant: the older name alone)
        def game_named(text):
            view = text.split("## By category: who executes it")[0]
            return all((" 50.0 " in (row(view, cat) or "")) for cat in ("os/sync", "game/main/core")) and not row(view, "**unclassified**")
        if not game_named(run(Path(t), samples=GAME_SAMPLES)):
            failures.append("longshot-game.exe's frames should be os/sync (hos_sync) and the game's, half a core each, none unclassified")
        named = 'GAME_MODULES = r"^(longshot(-game)?(\\.exe)?|game\\.so)$"'
        if cats.count(named) != 1 or game_named(run(Path(t), cats.replace(named, 'GAME_MODULES = r"^(longshot\\.exe|longshot)$"'), samples=GAME_SAMPLES)):
            failures.append("CONTROL: with the game's module matched under its older name alone, longshot-game.exe's frames must be unclassified")
        # (the Rust builder's objects: a piece, a cold part and a lifted unit's own symbol are game code, lift_a64_rt's site_call
        # an indirect call, a lifter.fp helper in a lifted unit float runtime; broken variants: each rule taken back alone)
        def pieces(text):
            view = text.split("## By category: who executes it")[0]
            return (" 60.0 " in (row(view, "game/lifted") or "") and not row(view, "**unclassified**")
                    and all(" 20.0 " in (row(view, cat) or "") for cat in ("runtime/indirect-calls", "runtime/float")))
        if not pieces(run(Path(t), guest=False, samples=PIECE_SAMPLES)):
            failures.append("the Rust builder's piece, cold part and unit symbol should be game/lifted (60 %), site_call and lifter.fp "
                            "runtime (20 % each), none unclassified")
        for what, a, b in (("objects", 'r"^(code_|lifted_)"', 'r"^code_"'), ("suffixes", r'(__s\d+)?(\.\w+)*$"', '$"'),
                           ("runtime object", 'r"^(lift_)?a64_', 'r"^a64_'), ("lifter helpers", 'r"^lifter\\.fp\\."', 'r"^nothing"')):
            old = cats.replace(a, b)
            if old == cats or pieces(run(Path(t), old, guest=False, samples=PIECE_SAMPLES)):
                failures.append(f"CONTROL: with the {what} rule taken back, the Rust builder's frames must not all be named")
        # (with a guest map, a piece and a mod body's cold part go to their function's subsystem, as the function itself)
        sub = run(Path(t), samples=PIECE_SAMPLES[:1] + ["2 sead::MainThread|longshot-game.exe+9010"] + PIECE_SAMPLES[2:]).split(
            "## By category: who executes it")[0]
        if " 60.0 " not in (row(sub, "game/main/core") or "") or " 20.0 " not in (row(sub, "game/lifted") or ""):
            failures.append("with --guest-map, f_<entry>.p2 and f_<entry>__s1.cold.1 should be game/main/core, the unit's "
                            "own symbol game/lifted (20 %), a wrapped body's piece f_1<entry>.p1 game/main/core too (60 % in all)")
        # (what may be published: no guest map, so no guest address and no game subsystem; lifted code is one row)
        pub = run(Path(t), guest=False, samples=SAMPLES + ["6 Thread_8000abcd|longshot.exe+1010"])   # (an unnamed thread)
        if re.search(r"Thread_[0-9a-fA-F]{8}", pub) or "unnamed thread" not in pub:
            failures.append("without --guest-map an unnamed thread's guest entry address must not be printed")
# (a Linux capture names longshot / longshot_vk.so, whose maps are not read: refused, even with Windows maps present)
        try:
            run(Path(t), samples=["0 sead::MainThread|longshot+1010;longshot+2020"])
            failures.append("a Linux capture should be refused, not mislabelled")
        except SystemExit as e:
            if "Linux capture" not in str(e):
                failures.append("a Linux capture failed for another reason: %s" % e)
        if re.search(r"f_[0-9a-fA-F]{8}", pub) or "game/main" in pub or not row(pub, "lifted game code"):
            failures.append("without --guest-map the report must print no guest address or subsystem, and one lifted row")
        if not row(pub.split("## By category: who executes it")[0], "game/lifted"):
            failures.append("without --guest-map lifted code should be the game/lifted category")
    sys.path.insert(0, str(ROOT / "scripts"))
    rep = importlib.import_module("profiling.cpu")
    with tempfile.TemporaryDirectory(prefix="cpu-calls-") as t:   # (HOS_HLE_STATS summaries: the last blocks only; rows end in ";")
        (Path(t) / "game.log").write_text(
            "[hos host] hle: 900 calls of 2 functions in 5 s\n[hos host] hle: 800 _ZN2nn2os9LockMutexEPNS0_9MutexTypeE;\n[hos host] hle: 100 nvnQueueSubmitCommands;\n"
            "[hos host] hle: 60 calls of 2 functions in 5 s\n[hos host] hle: 50 _ZN2nn2os9LockMutexEPNS0_9MutexTypeE;\n[hos host] hle: 10 nvnQueueSubmitCommands;\n"
            "[hos host] vk: something else\n", encoding="utf-8")
        cps, secs = rep.hle_calls(t, blocks=1)
        if secs != 5.0 or cps.get("_ZN2nn2os9LockMutexEPNS0_9MutexTypeE") != 10.0 or cps.get("nvnQueueSubmitCommands") != 2.0:
            failures.append("hle_calls should read the last block only: %r %r" % (secs, cps))
    with tempfile.TemporaryDirectory(prefix="cpu-gpu-") as t:   # (two GPUs: the report names the one the renderer chose)
        (Path(t) / "game.log").write_text(
            "[hos host] vk: device 0: Integrated GPU, Vulkan 1.3, driver 0x1, type 1\n"
            "[hos host] vk: device 1: Discrete GPU, Vulkan 1.4, driver 0x2, type 2\n"
            "[hos host] vk: Discrete GPU, Vulkan 1.4, driver 0x2; mesh shaders used, host memory import yes, pipeline libraries yes\n",
            encoding="utf-8")
        gpu = rep.machine(t).get("gpu", "")
        if not gpu.startswith("Discrete GPU"):
            failures.append("machine() should name the chosen GPU, not device 0: %r" % gpu)
    if rep.calls_key("imp__ZN2nn2os9LockMutexEPNS0_9MutexTypeE") != "_ZN2nn2os9LockMutexEPNS0_9MutexTypeE" or \
            rep.calls_key("n_nvnQueueSubmitCommands") != "nvnQueueSubmitCommands":
        failures.append("calls_key does not map frame keys to the counter's names")
    # (descriptions lose sentences that state a measurement, and keep behaviour that only sounds like one)
    for text, measured in (("About 740 a frame; the cost is the wake.", True), ("0.8 % of on-CPU.", True),
                           ("A third of all on-CPU samples are under it.", True), ("It runs 7,600 times a second.", True),
                           ("Havok navigation: a second avoidance kernel.", False), ("Finds a draw that samples a target.", False),
                           ("Spins for up to 20 us (HOS_SPIN_US) on a flag.", False),
                           ("Three of four waits end inside the spin.", True), ("What is left is two or three cache misses a lookup.", True),
                           ("A larger cache was measured worse.", True), ("Waits for one of the six cores.", False),
                           ("Selects one of two buffers and waits for its fence.", False),
                           ("Workers wait hundreds of times a frame.", True),
                           ("The game creates over a hundred command buffers a frame.", True),
                           ("Marks one bit for a few hundred pages.", False)):
        if bool(rep.MEASURE.search(text)) != measured:
            failures.append("measurement filter: %r should %sbe dropped" % (text, "" if measured else "not "))
    if rep.nn_name("imp__ZN2nn2os14WaitLightEventEPNS0_14LightEventTypeE") != "nn::os::WaitLightEvent":
        failures.append("nn_name does not demangle the HLE entry")
    with tempfile.TemporaryDirectory(prefix="cpu-linux-") as t:   # (a Steam Deck's capture: ELF maps and glibc's exports)
        lm = Path(t)
        (lm / "longshot-game.map").write_text(ELF_GAME_MAP, encoding="utf-8")
        (lm / "longshot_vk.so.map").write_text(ELF_VK_MAP, encoding="utf-8")
        (lm / "libc.so.6.nm").write_text("0000000000001000 T syscall@@GLIBC_2.2.5\n0000000000002000 i memcpy@@GLIBC_2.14\n"
                                         "0000000000003000 T __nptl_death_event@@GLIBC_PRIVATE\n"
                                         "0000000000004000 T __lll_lock_wait_private@@GLIBC_PRIVATE\n", encoding="utf-8")
        n = rep.Names(str(lm))
        got = {f: n.of(f)[4] for f in ("longshot+1010", "longshot-game+2010", "longshot_vk.so+1010", "libc.so.6+101b",
                                       "libc.so.6+2040", "libc.so.6+3045", "longshot+4010")}
        want = {"longshot+1010": "f_80001000", "longshot-game+2010": "hos_cv_sleep", "longshot_vk.so+1010": "_ZN5mkwvk4drawEv",
                "libc.so.6+101b": "syscall", "libc.so.6+2040": "memcpy", "libc.so.6+3045": "__nptl_death_event",
                "longshot+4010": "[longshot-game .plt]"}
        if got != want:
            failures.append("Linux capture: names %r, want %r" % (got, want))
        if n.of("longshot+1010")[3] != "game/lifted" or n.of("longshot_vk.so+1010")[1] != "vk_vk_draw.o":
            failures.append("Linux capture: the game's module or the renderer's LTO object: %r %r"
                            % (n.of("longshot+1010"), n.of("longshot_vk.so+1010")))
        stack = lambda *fr: [n.of(f) for f in fr]
        for fr, waits in ((("libc.so.6+101b", "longshot+1010"), True), (("libc.so.6+3045", "longshot+1010"), True),
                          (("libc.so.6+2040", "longshot+1010"), False), (("libc.so.6+101b", "longshot-game+2810"), False),
                          (("libc.so.6+4010", "longshot-game+2810"), True),   # (a futex wake; a lock taken in a wake still waits,
                          (("libc.so.6+101b", "longshot-game+2c10", "longshot-game+2810"), True),   # through the lock's own wait)
                          (("libc.so.6+101b", "longshot-game+3010"), False)):   # (a wake's word first in one name)
            if n.blocked(stack(*fr)[0], stack(*fr)) != waits:
                failures.append("Linux capture: %s %s" % (fr, "should wait" if waits else "is CPU time (memcpy, a futex wake)"))
        # (no exports listed: glibc unnamed, a wait only under a wait of ours; the same leaf under the game's code is CPU time)
        (lm / "libc.so.6.nm").unlink()
        n = rep.Names(str(lm))
        for fr, waits in ((("libc.so.6+101b", "longshot-game+2010", "longshot+1010"), True), (("libc.so.6+101b", "longshot+1010"), False),
                          (("libc.so.6+101b", "longshot-game+2c10", "longshot-game+2810"), True), (("libc.so.6+101b", "longshot-game+2810"), False)):
            if n.blocked(stack(*fr)[0], stack(*fr)) != waits:
                failures.append("Linux capture, glibc unnamed: %s should %s" % (fr[1], "wait" if waits else "be CPU time"))
        # (the lifted game linked apart, game.so (RX_GAME_MODULE): its own map, the game's code)
        (lm / "game.so.map").write_text(ELF_GAME_MAP, encoding="utf-8")
        if rep.Names(str(lm)).of("game.so+1010")[3] != "game/lifted":
            failures.append("Linux capture: game.so's lifted code is not the game's: %r" % (rep.Names(str(lm)).of("game.so+1010"),))
        # (an executable's map, not position-independent: its base is its first row's page, lld's 0x200000 or another)
        (lm / "exe.map").write_text(ELF_GAME_MAP.replace("              2e0              2e0", "           2032e0           2032e0")
                                    .replace("             1000             1000     3000", "           204000           204000     3000")
                                    .replace("             1000             1000      800", "           204000           204000      800"), encoding="utf-8")
        eb, er = importlib.import_module("profiling.symbols").read_map(str(lm / "exe.map"))
        if eb != 0x203000 or (0x204000, "f_80001000") not in [r[:2] for r in er]:
            failures.append("Linux capture: an executable's map based at %#x, first function %r" % (eb, er[:1]))
        # (Windows as before: ntdll without names is CPU time, whatever is under it)
        if n.blocked(n.of("ntdll.dll+10"), [n.of("ntdll.dll+10")]):
            failures.append("Windows: an unnamed ntdll sample with no frame of ours counted as a wait")
    c = importlib.import_module("profiling.cpu_categories")
    for r in c.RULES:
        if len(r) != 4 or not isinstance(r[3], str):
            failures.append("a rule is not (module, object, symbol, category): %r" % (r,))
    if failures:
        raise SystemExit("\n".join(failures))
    print("PASS perf.py cpu: owner and self views, guest subsystems, threads, descriptions, unclassified; control caught")


if __name__ == "__main__":
    main()
