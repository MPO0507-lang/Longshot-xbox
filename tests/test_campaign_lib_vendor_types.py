"""game/campaign-lib/vendor.py leaves no import of the package bare, type-only ones included.

`longshot-builder mod vendor` rewrites the package's imports a mod runs to its vendored copy, but leaves as written an
import TypeScript drops (one used for its types alone, `import type ... from "@longshot/campaign-lib/maps/map"`). That
one resolves only through game/mods/node_modules/@longshot/campaign-lib, a link vendor.py makes and nothing commits: a
clean checkout's type check, or a shipped mod's, fails on it. vendor.py points each such import, after `mod vendor`,
at the declarations vendored beside the copy (`../vendor/@longshot/campaign-lib@<version>/dist/maps/map.js`, from the
file's own folder), stops naming one whose declarations were not vendored, and `--check` fails on one left bare.

The script runs from a copy in a scratch tree, with a stand-in builder and tsgo (shell scripts, so the check is POSIX
only).

python -I -B tests/test_campaign_lib_vendor_types.py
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
VERSION = "0.1.0"
COPY = f"vendor/@longshot/campaign-lib@{VERSION}"
RECORD = ('{"packages": [{"name": "@longshot/campaign-lib", "version": "%s", "license": "MIT", "sha256": "x", '
          '"files": ["dist/maps/map.js", "dist/maps/map.d.ts"]}]}' % VERSION)


def tool(path, text):
    path.write_text("#!/bin/sh\n" + text, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


def run(tree, builder, tsgo, *more):
    return subprocess.run([sys.executable, "-I", str(tree / "game" / "campaign-lib" / "vendor.py"),
                           "--builder", str(builder), "--tsgo", str(tsgo), *more], capture_output=True, text=True)


def main():
    with tempfile.TemporaryDirectory() as d:
        tree = Path(d)
        lib = tree / "game" / "campaign-lib"
        lib.mkdir(parents=True)
        shutil.copy(VENDOR, lib / "vendor.py")
        core = tree / "game" / "mods" / "campaign-core"
        (core / "types").mkdir(parents=True)
        (core / "mod.toml").write_text('id = "system/campaign-core"\n')
        (core / "types" / "longshot.d.ts").write_text("// api\n")
        tools = tree / "tools"
        tools.mkdir()
        # (tsgo builds dist/: the module and its declarations)
        tsgo = tool(tools / "tsgo", 'mkdir -p "$2/dist/maps" && echo "export const LIFT = 1;" > "$2/dist/maps/map.js"'
                    ' && echo "export type Vec3 = number[];" > "$2/dist/maps/map.d.ts"\n')
        # (mod vendor copies what the mod's value import reaches, maps/map with its declarations, and records it; the
        #  value import is already the vendored path, the type-only ones are left as written, as the real one does)
        builder = tool(tools / "builder", f'mkdir -p "$3/{COPY}/dist/maps" && cp "{lib}/dist/maps/map.js" '
                       f'"{lib}/dist/maps/map.d.ts" "$3/{COPY}/dist/maps/" && echo \'{RECORD}\' > "$3/vendor/longshot-vendor.json"'
                       ' && echo "vendored @longshot/campaign-lib@0.1.0"\n')
        mod = tree / "game" / "mods" / "campaign-maps"
        (mod / "src" / "state").mkdir(parents=True)
        (mod / "test").mkdir()
        (mod / "mod.toml").write_text('id = "system/campaign-maps"\n')
        value = f'import {{ LIFT }} from "../{COPY}/dist/maps/map.js";\n'
        (mod / "src" / "a.ts").write_text(value + 'import type { Vec3 } from "@longshot/campaign-lib/maps/map";\n')
        (mod / "src" / "state" / "b.ts").write_text("export type {\n  Vec3,\n} from '@longshot/campaign-lib/maps/map';\n")
        (mod / "test" / "t.test.ts").write_text('const v: import("@longshot/campaign-lib/maps/map").Vec3 = [];\n')

        r = run(tree, builder, tsgo)
        out = r.stdout + r.stderr
        if r.returncode != 0:
            raise SystemExit(f"vendor.py failed on a mod whose type-only imports' declarations are vendored:\n{out}")
        want = {
            mod / "src" / "a.ts": value + f'import type {{ Vec3 }} from "../{COPY}/dist/maps/map.js";\n',
            mod / "src" / "state" / "b.ts": f"export type {{\n  Vec3,\n}} from '../../{COPY}/dist/maps/map.js';\n",
            mod / "test" / "t.test.ts": f'const v: import("../{COPY}/dist/maps/map.js").Vec3 = [];\n',
        }
        for p, text in want.items():
            got = p.read_text()
            if got != text:
                raise SystemExit(f"{p.relative_to(tree)}: the type-only import should point at the vendored "
                                 f"declarations from its own folder:\n--- want\n{text}--- got\n{got}")

        # (--check: a bare import of the package left in a mod fails, naming the file)
        r = run(tree, builder, tsgo, "--check")
        if r.returncode != 0:
            raise SystemExit(f"--check failed on a mod with no bare import left:\n{r.stdout}{r.stderr}")
        (mod / "src" / "c.ts").write_text('import type { Vec3 } from "@longshot/campaign-lib/maps/map";\n')
        r = run(tree, builder, tsgo, "--check")
        out = r.stdout + r.stderr
        if r.returncode == 0 or "src/c.ts" not in out:
            raise SystemExit(f"--check should fail naming src/c.ts, its import of the package left bare, got exit "
                             f"{r.returncode}:\n{out}")

        # (a type-only import whose declarations mod vendor did not copy: vendor.py stops, naming it, never a path to
        #  a file that is not there)
        (mod / "src" / "c.ts").write_text('import type { Lamp } from "@longshot/campaign-lib/maps/light";\n')
        r = run(tree, builder, tsgo)
        out = r.stdout + r.stderr
        if r.returncode == 0 or "maps/light" not in out or "src/c.ts" not in out:
            raise SystemExit(f"a type-only import of undeclared maps/light: vendor.py should stop naming src/c.ts and "
                             f"the module, got exit {r.returncode}:\n{out}")
    print("ok: vendor.py points type-only imports of the package at the vendored declarations, --check fails on a "
          "bare one, and an import with no vendored declarations stops it")


if __name__ == "__main__":
    if os.name == "nt":
        print("skip: the stand-in tools are shell scripts")
    else:
        main()
