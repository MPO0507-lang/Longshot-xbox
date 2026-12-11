"""game/campaign-lib/vendor.py says why it cannot build the package, not a type error after it.

The package builds against the API types of the campaign systems' core mod (game/campaign-lib/tsconfig.json includes
game/mods/campaign-core/types, which vendor.py writes with `longshot-builder mod types`). Where that mod is not in the
checkout, or `mod types` fails, vendor.py stops there, naming the folder or giving the builder's own words, before
tsgo runs. The script runs from a copy in a scratch tree, with a stand-in builder and tsgo (shell scripts, so the
check is POSIX only).

python -I -B tests/test_campaign_lib_vendor.py
"""
import os
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

RUN_ALL_SKIP = {"windows": "the stand-in builder and tsgo are shell scripts"}
ROOT = Path(__file__).resolve().parents[1]
VENDOR = ROOT / "game" / "campaign-lib" / "vendor.py"


def tool(path, text):
    path.write_text("#!/bin/sh\n" + text, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


def run(tree, builder, tsgo):
    return subprocess.run([sys.executable, "-I", str(tree / "game" / "campaign-lib" / "vendor.py"),
                           "--builder", str(builder), "--tsgo", str(tsgo)], capture_output=True, text=True)


def main():
    with tempfile.TemporaryDirectory() as d:
        tree = Path(d)
        lib = tree / "game" / "campaign-lib"
        lib.mkdir(parents=True)
        shutil.copy(VENDOR, lib / "vendor.py")
        (tree / "game" / "mods").mkdir()
        tools = tree / "tools"
        tools.mkdir()
        tsgo = tool(tools / "tsgo", "echo \"error TS2304: Cannot find name 'Mod'.\"\nexit 2\n")
        builder = tool(tools / "builder", "echo 'mod types: mod.toml: no such file' >&2\nexit 1\n")

        # (no core mod in the checkout: said by its folder, tsgo never run)
        r = run(tree, builder, tsgo)
        out = r.stdout + r.stderr
        if r.returncode == 0 or "game/mods/campaign-core" not in out or "TS2304" in out:
            raise SystemExit("no campaign-core: vendor.py should stop naming game/mods/campaign-core before tsgo runs, "
                             "got exit %d:\n%s" % (r.returncode, out))

        # (the core mod is there and `mod types` fails: the builder's words, tsgo never run)
        (tree / "game" / "mods" / "campaign-core").mkdir()
        (tree / "game" / "mods" / "campaign-core" / "mod.toml").write_text('id = "system/campaign-core"\n')
        r = run(tree, builder, tsgo)
        out = r.stdout + r.stderr
        if r.returncode == 0 or "mod.toml: no such file" not in out or "TS2304" in out:
            raise SystemExit("mod types failing: vendor.py should stop with the builder's words before tsgo runs, "
                             "got exit %d:\n%s" % (r.returncode, out))

        # (a system/ core mod: `mod types` writes its API types and still exits non-zero, its environment's types being
        #  Longshot's own built-in mods' alone: the build goes on, to tsgo)
        builder = tool(tools / "builder", "mkdir -p \"$3/types\" && echo '// api' > \"$3/types/longshot.d.ts\"\n"
                       "echo 'mod types: id: system/ is Longshot'\"'\"'s own built-in mods: types/longshot-env.d.ts not written' >&2\nexit 1\n")
        r = run(tree, builder, tsgo)
        out = r.stdout + r.stderr
        if "TS2304" not in out:
            raise SystemExit("mod types writing the types and exiting non-zero: vendor.py should go on to tsgo, "
                             "got exit %d:\n%s" % (r.returncode, out))
    print("ok: vendor.py names a missing core mod and a failed mod types, and goes on when the types are written")


if __name__ == "__main__":
    if os.name == "nt":
        print("skip: the stand-in tools are shell scripts")
    else:
        main()
