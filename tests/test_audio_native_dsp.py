"""The mixer on the Rust kernels (HOS_NATIVE_AUDIO_DSP) gives its own C loops' samples and state, and how long each takes.

host/nn_audio.c from its constants to render_frame's end is cut out and compiled around authored voices
(tests/audio_native_dsp_test.c): ADPCM and PCM16 at steps below, at and above 1, looping, wave buffers that end within a
frame, formats the kernels leave to the C, volumes ramped and at 0, clipping, values that are not numbers, a splitter
with filters, sub mixes, the effects, the limiter, the pad's speaker. Each scene runs with the switch off, on, and flipped
every frame (as HOS_AB may flip it): every PCM sample and the state after every frame must be the same bits. The kernels
are game/crates/hos-audio-dsp's, built here as the game's are (cargo, the game profile) and linked as a library.

Then each way is timed on 64 voices and the two printed: a look, never a failure. --march x86-64-v3 builds both for the
CPU level the game is built for (the C with no contraction either way, as the game's).

Each change of BROKEN to the cut source must make the fixture fail: the comparison has teeth.
No game, no audio device.

python -I -B tests/test_audio_native_dsp.py [--cc clang] [--cargo cargo] [--march x86-64-v3]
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

RUN_ALL_ARGS = {"linux": ["--cc", "{cc}", "--cargo", "{cargo}"], "windows": ["--cc", "{clang}", "--cargo", "{cargo}"]}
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
     "if (au_native && v->nwb && v->started_wb && (", "if (au_native && v->nwb && ("),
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
    parser.add_argument("--march", default=None, help="the CPU level both sides are built for (the game's: x86-64-v3)")
    parser.add_argument("--source", type=Path, default=ROOT / "host/nn_audio.c")
    args = parser.parse_args()
    cc = parse_compiler(args.cc) if args.cc else [shutil.which("clang") or shutil.which("cc") or ""]
    cargo = args.cargo or os.environ.get("LONGSHOT_CARGO") or shutil.which("cargo")
    if not cc[0] or not cargo:
        print("SKIP: no C compiler or no cargo")
        return
    source = args.source.read_text(encoding="utf-8")
    mixer = between(source, "#define FRAME 240", "/* (the output's platform parts")
    library = kernels(cargo, args.march)
    system = ["-lntdll", "-luserenv", "-lws2_32", "-lbcrypt"] if os.name == "nt" else ["-lpthread", "-ldl", "-lm"]
    with tempfile.TemporaryDirectory(prefix="audio-native-dsp-") as temporary:
        folder = Path(temporary)

        def fixture(text, name):
            (folder / "audio_native_dsp.inc").write_text(text, encoding="utf-8")
            executable = folder / (name + ".exe")
            command = [*cc, "-std=c11", "-O2", "-ffp-contract=off", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function",
                       "-Wno-unused-variable", "-Wno-unused-parameter", "-Wno-unused-but-set-variable",
                       *(["-march=" + args.march] if args.march else []),
                       "-include", str(ENV_ON_H), "-I" + str(folder), str(ROOT / "tests/audio_native_dsp_test.c"),
                       library, *system, "-lm", "-o", str(executable)]
            built = run(command, timeout=300)
            if built.returncode:
                print(built.stdout + built.stderr, end="", file=sys.stderr)
                raise SystemExit("the fixture did not compile (%s)" % name)
            return run([str(executable)], timeout=600)

        result = fixture(mixer, "fixture")
        print(result.stdout, end="")
        print(result.stderr, end="", file=sys.stderr)
        if result.returncode:
            raise SystemExit(result.returncode)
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
