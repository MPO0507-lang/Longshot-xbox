"""HOS_NATIVE_SYNC_FAST's bridge, run for real: host/nn_os_sync.c itself (with host/nn_os_sync_native.h and
host/nn_os_sync_native_hle.h) compiled whole around a stand-in host (tests/native_sync_bridge_test.c) and linked with
game/crates/hos-sync's library, built here as the game's Rust is. Every step goes through the entry points the game
calls (imp_<nn::os function>) and the host's own (hos_event_signal). No game, no window.

What it runs:

- WaitAny over an event holder and a semaphore holder, the events and the semaphore native: a thread asleep in WaitAny
  (its sleep given no end of its own, so only a notification wakes it) is woken once by SignalEvent, by hos_event_signal
  and by ReleaseSemaphore, and by no signal of an unwatched event; the auto-clear event's signal is consumed by the
  WaitAny it ended; the semaphore's count is left for an acquire; a manual event stays ready until it is cleared; a
  TimedWaitAny of the longest time there is sleeps (its end is not a sum that wrapped to the past). The same steps with
  HOS_NATIVE_SYNC_FAST=0: one loop, both ways.
- a mutex's number in its guest MutexType (HOS_MUTEX_GUEST_ID unset, =1 and =0): written at the first lock with its
  page marked, not again while it names the mutex, never with =0; and a lock that writes it and then waits for the
  mutex's owner has marked the page while it still waits.
- the switch itself, a fresh process for each environment: a diagnostic that is set and off (HOS_WAKE_LAT=0,
  HOS_WAIT_LOG=off, HOS_MUTEX_WATCH=0, HOS_MUTEX_TRACE=0 ...) leaves the native objects on; each one that is on, and
  HOS_NATIVE_SYNC_FAST=0, keeps nn_os_sync.c's own.

Each change of BROKEN to the sources must make it fail: the checks have teeth. The fixture runs without the shell's
HOS_ variables.

Windows only: the fixture compiles nn_os_sync.c against Win32's own locks and threads, with llvm-mingw's clang
(LONGSHOT_MINGW, which tests/run_all.py sets, or the checkout's tools/llvm-mingw), the one that links the crate's
x86_64-pc-windows-gnullvm library.

python -I -B tests/test_native_sync_bridge.py [--cc clang] [--cargo cargo]
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

RUN_ALL_ARGS = {"windows": ["--cargo", "{cargo}"]}
RUN_ALL_SKIP = {"linux": "the fixture compiles host/nn_os_sync.c against Win32's locks and threads: run on Windows"}
RUN_ALL_READS = ["game/crates/hos-sync/**", "game/crates/host-sys/**", "host/hos.h", "builder/rt/**"]

ROOT = Path(__file__).resolve().parents[1]
ENV_ON_H = ROOT / "gpu/vk/compat/longshot_env.h"   # (env_on, the switches' rule)
SOURCES = ("host/nn_os_sync.c", "host/nn_os_sync_native.h", "host/nn_os_sync_native_hle.h")
FIXTURE = "tests/native_sync_bridge_test.c"

# (the environment, the way the run must go: 1 the native objects) The scenarios, whole
RUNS = [({}, 1), ({"HOS_NATIVE_SYNC_FAST": "0"}, 0), ({"HOS_MUTEX_GUEST_ID": "1"}, 1), ({"HOS_MUTEX_GUEST_ID": "0"}, 1)]
# The switch alone. A diagnostic set and off does not take it away; one that is on does
SWITCH = [({"HOS_NATIVE_SYNC_FAST": "1"}, 1), ({"HOS_NATIVE_SYNC_FAST": "off"}, 0),
          ({"HOS_WAKE_LAT": "0"}, 1), ({"HOS_WAIT_LOG": "off"}, 1), ({"HOS_LONG_WAITS": "false"}, 1),
          ({"HOS_WAKE_LAT": "no", "HOS_WAIT_LOG": "0", "HOS_LONG_WAITS": "OFF"}, 1),
          ({"HOS_MUTEX_WATCH": "0"}, 1), ({"HOS_MUTEX_TRACE": "0"}, 1), ({"HOS_MUTEX_TRACE": "-1"}, 1),
          ({"HOS_MUTEX_TRACE": "5x"}, 1), ({"HOS_PROFILE_GATE": "Main"}, 1),
          ({"HOS_WAKE_LAT": "1"}, 0), ({"HOS_WAIT_LOG": "1"}, 0), ({"HOS_LONG_WAITS": "on"}, 0),
          ({"HOS_MUTEX_WATCH": "106a387d58"}, 0), ({"HOS_MUTEX_TRACE": "5"}, 0), ({"HOS_WAIT_WHO": "Main"}, 0),
          ({"HOS_PROFILE_GATE": "Main:7100001234"}, 0)]

# (what the change breaks, the file, the text, what it becomes: each must make the checks fail)
BROKEN = [
    ("WaitAny polls nn_os_sync.c's own event while the events are native", "host/nn_os_sync.c",
     "return native ? hos_sync_event_peek(h->event) : event_peek(obj_nockpt(h->event, K_EVENT));",
     "return event_peek(obj_nockpt(h->event, K_EVENT));"),
    ("WaitAny polls nn_os_sync.c's own semaphore while the semaphores are native", "host/nn_os_sync.c",
     "        if (native) return hos_sync_sema_ready(h->event);\n", ""),
    ("the native SignalEvent does not notify WaitAny", "host/nn_os_sync_native_hle.h",
     "    if (hos_sync_event_signal(key)) nat_poke(key);", "    hos_sync_event_signal(key);"),
    ("the native ReleaseSemaphore does not notify WaitAny", "host/nn_os_sync_native_hle.h",
     "    hos_sync_sema_release(key, n);\n    nat_poke(key);", "    hos_sync_sema_release(key, n);"),
    ("a timed WaitAny's end is its time added to the clock, whatever the sum", "host/nn_os_sync.c",
     "timeout_ns > INT64_MAX - start ? INT64_MAX : start + timeout_ns;", "(int64_t)((uint64_t)start + (uint64_t)timeout_ns);"),
    ("the guest word's page not marked when the Rust wrote it", "host/nn_os_sync_native_hle.h",
     "void hos_sync_native_wrote(uint32_t *word) { HOS_WRITTEN(word, 4); }", "void hos_sync_native_wrote(uint32_t *word) { (void)word; }"),
    ("HOS_MUTEX_GUEST_ID=0 still gives the Rust the guest word", "host/nn_os_sync_native_hle.h",
     "    if (!mode || key < MUTEX_GUEST_LOW", "    if (key < MUTEX_GUEST_LOW"),
    ("a diagnostic that is set and off takes the switch away", "host/nn_os_sync_native.h",
     "        if (env_on(flags[i])) return flags[i];", "        if (getenv(flags[i]) && *getenv(flags[i])) return flags[i];"),
    ("HOS_MUTEX_WATCH=0 takes the switch away", "host/nn_os_sync_native.h",
     '    if (watch_mutex()) return "HOS_MUTEX_WATCH";', '    if (getenv("HOS_MUTEX_WATCH")) return "HOS_MUTEX_WATCH";'),
    ("HOS_WAKE_LAT=1 no longer keeps nn_os_sync.c's objects", "host/nn_os_sync_native.h",
     '"HOS_WAIT_LOG", "HOS_LONG_WAITS", "HOS_WAKE_LAT"};', '"HOS_WAIT_LOG", "HOS_LONG_WAITS"};'),
]


def run(command, **more):
    flags = subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS if os.name == "nt" else 0
    return subprocess.run(command, creationflags=flags, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", **more)


def compiler(given):
    """--cc, else $CC, else llvm-mingw's clang (LONGSHOT_MINGW, else the checkout's tools/llvm-mingw); None for none"""
    for configured in (given, os.environ.get("CC")):
        if configured:
            return shutil.which(configured) or configured
    for mingw in (os.environ.get("LONGSHOT_MINGW", ""), str(ROOT / "tools" / "llvm-mingw")):
        clang = os.path.join(mingw, "bin", "clang.exe")
        if mingw and os.path.isfile(clang):
            return clang
    return None


def library(cargo):
    """The crate as a static library, built as the game's Rust is: its file"""
    command = [cargo, "rustc", "--locked", "-p", "hos-sync", "--lib", "--profile", "game", "--crate-type", "staticlib",
               "--target", "x86_64-pc-windows-gnullvm", "--message-format=json"]
    result = run(command, cwd=ROOT, timeout=1800)
    found = None
    for line in result.stdout.splitlines():
        try:
            message = json.loads(line)
        except ValueError:
            continue
        if message.get("reason") == "compiler-artifact" and message.get("target", {}).get("name") in ("hos_sync", "hos-sync"):
            found = next((name for name in message["filenames"] if name.endswith((".a", ".lib"))), found)
    if result.returncode or not found:
        print(result.stderr, end="", file=sys.stderr)
        raise SystemExit("game/crates/hos-sync did not build: " + " ".join(command))
    return found


def environment(cc, more):
    """The shell's without its HOS_ switches, with the compiler's DLL directory on PATH, and the case's own"""
    env = {name: value for name, value in os.environ.items() if not name.upper().startswith("HOS_")}
    cc_dir = str(Path(cc).resolve().parent)
    path_key = next((k for k in env if k.upper() == "PATH"), "PATH")
    env[path_key] = cc_dir + os.pathsep + env.get(path_key, "")
    env.update(more)
    return env


def checked(cc, lib, folder, texts):
    """The fixture built from texts (path -> source) in folder and run through SWITCH and RUNS: None, or what failed"""
    for path, text in texts.items():
        (folder / path).parent.mkdir(parents=True, exist_ok=True)
        (folder / path).write_text(text, encoding="utf-8", newline="\n")
    exe = folder / "fixture.exe"
    # (the sources' other headers from the checkout: hos.h, the lift runtime's a64.h)
    built = run([cc, "-std=gnu11", "-O1", "-Wall", "-Wextra", "-Wno-unused-function", "-include", str(ENV_ON_H),
                 "-I" + str(ROOT / "host"), "-I" + str(ROOT / "builder" / "rt"), str(folder / FIXTURE), lib,
                 "-lntdll", "-luserenv", "-lws2_32", "-lbcrypt", "-o", str(exe)], timeout=600)
    if built.returncode:
        return "the fixture did not compile:\n" + built.stdout + built.stderr
    for env, native in SWITCH:
        said = run([str(exe), "switch"], env=environment(cc, env), timeout=60)
        if said.returncode or "native %d" % native not in said.stdout.splitlines():
            return "with %s the run is on %s (%s)" % (
                env, "nn_os_sync.c's own objects, not the native ones" if native else "the native objects, not nn_os_sync.c's own",
                (said.stdout + said.stderr).strip().splitlines()[-1:] or said.returncode)
    out = []
    for env, native in RUNS:
        try:
            result = run([str(exe), "run", str(native)], env=environment(cc, env), timeout=120)
        except subprocess.TimeoutExpired:
            return "with %s the fixture did not end" % env
        if result.returncode or "PASS" not in result.stdout:
            return "with %s: %s" % (env, (result.stderr.strip().splitlines() or ["exit %d" % result.returncode])[-1])
        out += ["  %s: %s" % (env or "the defaults", line) for line in result.stdout.splitlines() if line.startswith(("ok", "PASS"))]
    print("\n".join(out))
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cc", default=None)
    parser.add_argument("--cargo", default=None)
    args = parser.parse_args()
    if os.name != "nt":
        print("SKIP: " + RUN_ALL_SKIP["linux"])
        return
    cc = compiler(args.cc)
    cargo = args.cargo or os.environ.get("LONGSHOT_CARGO") or shutil.which("cargo")
    if not cc or not cargo:
        print("SKIP: no llvm-mingw clang (LONGSHOT_MINGW) or no cargo")
        return
    texts = {path: (ROOT / path).read_text(encoding="utf-8") for path in SOURCES + (FIXTURE,)}
    lib = library(cargo)
    with tempfile.TemporaryDirectory(prefix="native-sync-bridge-") as temporary:
        failed = checked(cc, lib, Path(temporary) / "real", texts)
        if failed:
            raise SystemExit("FAIL: " + failed)
        with open(os.devnull, "w") as quiet:
            for number, (what, path, old, new) in enumerate(BROKEN):
                if texts[path].count(old) != 1:
                    raise SystemExit("broken variant %r: its text is in %s %d times, not once" % (what, path, texts[path].count(old)))
                stdout, sys.stdout = sys.stdout, quiet
                try:
                    failed = checked(cc, lib, Path(temporary) / ("broken%d" % number), {**texts, path: texts[path].replace(old, new)})
                finally:
                    sys.stdout = stdout
                if not failed or "did not compile" in failed:
                    raise SystemExit("broken variant %r %s" % (what, "passed: the checks do not see it" if not failed else failed))
                print("  caught: %s (%s)" % (what, failed.splitlines()[0]))
    print("PASS: the native bridge through nn_os_sync.c's entry points, %d environments of the switch, %d broken variants caught"
          % (len(SWITCH), len(BROKEN)))


if __name__ == "__main__":
    main()
