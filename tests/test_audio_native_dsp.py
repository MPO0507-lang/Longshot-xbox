"""The mixer on the Rust kernels (HOS_NATIVE_AUDIO_DSP) gives its own C loops' samples and state, and how long each takes.

host/nn_audio.c from its constants to render_frame's end is cut out and compiled around authored voices
(tests/audio_native_dsp_test.c): ADPCM and PCM16 at steps below, at and above 1, looping, wave buffers that end within a
frame, formats the kernels leave to the C, volumes ramped and at 0, clipping, values that are not numbers, a splitter
with filters, sub mixes, the effects, the limiter, the pad's speaker. Each scene runs with the switch off, on, and flipped
every frame (as HOS_AB may flip it): every PCM sample and the state after every frame must be the same bits. The kernels
are game/crates/hos-audio-dsp's, built here as the game's are (cargo, the game profile) and linked as a library.

Then each way is timed on 64 voices, in turn, five rounds each on a monotonic clock, and the medians and every round
printed: a look, never a failure. The CPU level of each side is its own: --c-march for the C, --rust-cpu for the
kernels, --march for both (the C with no contraction either way, as the game's). A release compiles the C for x86-64-v3
and carries its Rust at Rust's baseline (scripts/longshot_builder.py), so its pairing is --c-march x86-64-v3 --rust-cpu
x86-64; a build from the checkout gives the Rust the C's level (the builder's rust.rs cc_env), --march x86-64-v3.

The fixture runs without the shell's HOS_ variables: the mixer reads HOS_NATIVE_AUDIO_DSP itself (the fixture checks it
finds the default, on), and a shell that set it to 0, or any other of the mixer's switches, must not change what is
compared.

Each change of BROKEN to the cut source must make the fixture fail: the comparison has teeth.
No game, no audio device.

python -I -B tests/test_audio_native_dsp.py [--cc clang] [--cargo cargo] [--march x86-64-v3]
    [--c-march x86-64-v3] [--rust-cpu x86-64]
(the compiler: --cc, else $CC; then on Windows LONGSHOT_MINGW's or the checkout's tools/llvm-mingw's clang, the one that
links the kernels' x86_64-pc-windows-gnullvm library; else clang or cc on PATH)
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (tests/srccut.py: python -I leaves this folder off the path)
from compiler_command import parse_compiler   # noqa: E402
from srccut import between   # noqa: E402

# (windows: no --cc. {clang} is $CLANG or PATH's, which may be MSVC's or not there at all; compiler() takes llvm-mingw's)
RUN_ALL_ARGS = {"linux": ["--cc", "{cc}", "--cargo", "{cargo}"], "windows": ["--cargo", "{cargo}"]}
RUN_ALL_READS = ["game/crates/hos-audio-dsp/**", "host/audio_dsp.h", "host/pad_speaker.h", "host/audio_source.h"]

ROOT = Path(__file__).resolve().parents[1]
ENV_ON_H = ROOT / "gpu/vk/compat/longshot_env.h"   # (env_on_or, the switches' rule, before the code cut out)

# (what the change breaks, the text, what it becomes: each must make the fixture fail)
BROKEN = [
    ("a run's source frames not counted as played",
     "                v->played += run.pos - v->pos;\n", ""),
    ("the ADPCM history not taken back from a run",
     ", v->yn1 = run.yn1, v->yn2 = run.yn2;", ";"),
    ("a run asked for before the wave buffer's start is set up",
     "if (runs && v->nwb && v->started_wb) {", "if (runs && v->nwb) {"),
    ("a ramp that starts a sample early",
     "hos_audio_dsp_mix_ramp(m->buf[b], out[ch], FRAME, g0, dg);", "hos_audio_dsp_mix_ramp(m->buf[b], out[ch], FRAME, g0 - dg, dg);"),
    ("the limiter's envelope not kept",
     "lim_env = hos_audio_dsp_limit(", "(void)hos_audio_dsp_limit("),
    ("the C's own filter changed (the kernels are held to the C, not the C to them)",
     "        z1 = b[2] * x + a[1] * y;\n", "        z1 = b[2] * x - a[1] * y;\n"),
]


def run(command, **more):
    flags = subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS if os.name == "nt" else 0
    return subprocess.run(command, creationflags=flags, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", **more)


def compiler(given):
    """The C compiler's command: --cc, else $CC; then on Windows the llvm-mingw's clang (LONGSHOT_MINGW, which
    tests/run_all.py sets to the checkout's tools/llvm-mingw, else that folder): the kernels are built for
    x86_64-pc-windows-gnullvm, which a stock clang found on PATH may compile for MSVC and fail to link. Else clang or cc
    on PATH; [] for none"""
    for configured in (given, os.environ.get("CC")):
        if configured:
            return parse_compiler(configured)
    if os.name == "nt":
        for mingw in (os.environ.get("LONGSHOT_MINGW", ""), str(ROOT / "tools" / "llvm-mingw")):
            clang = os.path.join(mingw, "bin", "clang.exe")
            if mingw and os.path.isfile(clang):
                return [clang]
    found = shutil.which("clang") or shutil.which("cc")
    return [found] if found else []


def fixture_environment(environ, cc=""):
    """The fixture's environment: the shell's without the HOS_ switches (HOS_NATIVE_AUDIO_DSP, HOS_AB, HOS_AUDIO_*, ...),
    so the mixer reads its defaults and the test alone says which loops a frame runs on; and the compiler's folder
    first on the path (llvm-mingw's runtime, libunwind.dll, is beside its clang: a compiler found through
    LONGSHOT_MINGW is not on the path, and the fixture then did not start)"""
    env = {name: value for name, value in environ.items() if not name.upper().startswith("HOS_")}
    folder = os.path.dirname(cc)
    if folder:
        path = next((name for name in env if name.upper() == "PATH"), "PATH")
        env[path] = folder + os.pathsep + env.get(path, "")
    return env


def c_flags(c_march, windows):
    """The fixture's flags that depend on the CPU level and the system. Off Windows, _POSIX_C_SOURCE on the command
    line: the forced include (longshot_env.h) brings <stdlib.h> in before the fixture's own lines, and glibc under
    -std=c11 has then chosen its features without clock_gettime and CLOCK_MONOTONIC"""
    return [*(["-march=" + c_march] if c_march else []), *([] if windows else ["-D_POSIX_C_SOURCE=200809L"])]


def kernels(cargo, march):
    """The crate as a static library, built as the game's Rust is: its file"""
    command = [cargo, "rustc", "--locked", "-p", "hos-audio-dsp", "--lib", "--profile", "game", "--crate-type", "staticlib",
               "--message-format=json"]
    if os.name == "nt":   # (llvm-mingw's Windows, the target the game's C and Rust are built for)
        command += ["--target", "x86_64-pc-windows-gnullvm"]
    env = dict(os.environ)
    if march:
        env["RUSTFLAGS"] = "-Ctarget-cpu=" + march
    result = run(command, cwd=ROOT, env=env, timeout=900)
    library = None
    for line in result.stdout.splitlines():
        try:
            message = json.loads(line)
        except ValueError:
            continue
        if message.get("reason") == "compiler-artifact" and message.get("target", {}).get("name") in ("hos_audio_dsp", "hos-audio-dsp"):
            library = next((name for name in message["filenames"] if name.endswith((".a", ".lib"))), library)
    if result.returncode or not library:
        print(result.stderr, end="", file=sys.stderr)
        raise SystemExit("the kernels did not build: " + " ".join(command))
    return library


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cc", default=None)
    parser.add_argument("--cargo", default=None)
    parser.add_argument("--march", default=None, help="the CPU level both sides are built for: --c-march and --rust-cpu in one")
    parser.add_argument("--c-march", default=None, help="the C's CPU level (a release's: x86-64-v3)")
    parser.add_argument("--rust-cpu", default=None, help="the kernels' CPU level (a release's: x86-64, Rust's baseline)")
    parser.add_argument("--source", type=Path, default=ROOT / "host/nn_audio.c")
    args = parser.parse_args()
    c_march, rust_cpu = args.c_march or args.march, args.rust_cpu or args.march
    cc = compiler(args.cc)
    cargo = args.cargo or os.environ.get("LONGSHOT_CARGO") or shutil.which("cargo")
    # (the environment's own rule, checked here: a shell's switch at 0 is not the fixture's)
    assert fixture_environment({"HOS_NATIVE_AUDIO_DSP": "0", "HOS_AB": "x", "hos_audio_stats": "1", "PATH": "p"}) == {"PATH": "p"}
    assert c_flags("x86-64-v3", False) == ["-march=x86-64-v3", "-D_POSIX_C_SOURCE=200809L"] and c_flags(None, True) == []
    if not cc or not cargo:
        print("SKIP: no C compiler or no cargo")
        return
    source = args.source.read_text(encoding="utf-8")
    mixer = between(source, "#define FRAME 240", "/* (the output's platform parts")
    library = kernels(cargo, rust_cpu)
    system = ["-lntdll", "-luserenv", "-lws2_32", "-lbcrypt"] if os.name == "nt" else ["-lpthread", "-ldl", "-lm"]
    with tempfile.TemporaryDirectory(prefix="audio-native-dsp-") as temporary:
        folder = Path(temporary)

        def fixture(text, name):
            (folder / "audio_native_dsp.inc").write_text(text, encoding="utf-8")
            executable = folder / (name + ".exe")
            command = [*cc, "-std=c11", "-O2", "-ffp-contract=off", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function",
                       "-Wno-unused-variable", "-Wno-unused-parameter", "-Wno-unused-but-set-variable",
                       *c_flags(c_march, os.name == "nt"),
                       "-include", str(ENV_ON_H), "-I" + str(folder), str(ROOT / "tests/audio_native_dsp_test.c"),
                       library, *system, "-lm", "-o", str(executable)]
            built = run(command, timeout=300)
            if built.returncode:
                print(built.stdout + built.stderr, end="", file=sys.stderr)
                raise SystemExit("the fixture did not compile (%s)" % name)
            return run([str(executable)], timeout=600, env=fixture_environment(os.environ, shutil.which(cc[0]) or cc[0]))

        result = fixture(mixer, "fixture")
        print(result.stdout, end="")
        print(result.stderr, end="", file=sys.stderr)
        if result.returncode:
            raise SystemExit("the fixture failed: exit code %d (0x%X)" % (result.returncode, result.returncode & 0xFFFFFFFF))
        for number, (what, old, new) in enumerate(BROKEN):
            if mixer.count(old) != 1:
                raise SystemExit("broken variant %r: its text is in the mixer %d times, not once" % (what, mixer.count(old)))
            result = fixture(mixer.replace(old, new), "broken%d" % number)
            if result.returncode == 0 or "FAIL" not in result.stderr:
                raise SystemExit("broken variant %r passed: the comparison does not see it" % what)
            print("  caught: " + what + " (" + result.stderr.strip().splitlines()[-1] + ")")
    print("PASS: %d broken variants caught" % len(BROKEN))


if __name__ == "__main__":
    main()
