#!/usr/bin/env python3
"""The campaign systems' shared code, built and copied into the system mods that use it.

The shared code is one package, game/campaign-lib (`@longshot/campaign-lib`): the data API's reader and each system's
structures, names and helpers, in TypeScript (src/). A system mod ships its own files only, so:

1. build: `tsgo -p game/campaign-lib` writes dist/ (JavaScript and declarations, never committed); a type error stops
   here. The JavaScript is then built once more without its comments (the declarations keep theirs). Its API types are a system mod's (game/mods/campaign-core/types, written here by `longshot-builder mod types`): without that mod in the checkout, or when mod types fails, it stops there and says so.
2. vendor: `longshot-builder mod vendor <mod>` in each game/mods/campaign-* whose src/ or test/ imports the package:
   only the files that mod reaches are copied into its vendor/, its imports rewritten to them, the copy recorded with
   its hash in vendor/longshot-vendor.json. The package is found through game/mods/node_modules/@longshot/campaign-lib
   (a link this script makes; node_modules/ is never committed). An import `mod vendor` leaves as written, one used
   for its types alone, is then pointed at the declarations vendored beside the copy, so nothing a mod commits needs
   that link; `--check` fails on one left bare.

Each mod ships its own copy and runs it as its own code, with its own permissions: nothing is loaded from another mod.

    python3 -I game/campaign-lib/vendor.py            # build, then vendor every campaign system mod
    python3 -I game/campaign-lib/vendor.py --check    # build, then fail if any mod's copy differs from the build

The builder: --builder, else $LONGSHOT_BUILDER, else build-linux/longshot-builder, else `longshot-builder` on PATH.
tsgo: --tsgo, else $TSGO, else `tsgo` on PATH (TypeScript 7's native compiler: npm's @typescript/native-preview)."""
import argparse
import glob
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys

PKG = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(PKG))
MODS = os.path.join(ROOT, "game", "mods")
NAME = "@longshot/campaign-lib"
SOURCE_DIRS = ("src", "test")


def build(tsgo, builder):
    # (the package's API types are the core mod's (tsconfig.json includes them): without that mod, or without its
    # types, the build would stop on tsgo's type errors, which do not say why)
    core = os.path.join(MODS, "campaign-core")
    if not os.path.isfile(os.path.join(core, "mod.toml")):
        sys.exit(f"{os.path.relpath(core, ROOT)} is not in this checkout: the package is built against its API types "
                 "(tsconfig.json), so it builds where the campaign systems' core mod is")
    if not os.path.isfile(os.path.join(core, "types", "longshot.d.ts")):
        run = subprocess.run([builder, "mod", "types", core], capture_output=True, text=True)
        # (judged by the types it wrote, not its exit: for a system/ id it writes them and still exits non-zero, the
        #  mod's environment's types (longshot-env.d.ts) being Longshot's own built-in mods' alone)
        if not os.path.isfile(os.path.join(core, "types", "longshot.d.ts")):
            sys.exit(f"longshot-builder mod types {os.path.relpath(core, ROOT)} failed (the package's API types):\n"
                     f"{run.stdout}{run.stderr}")
    shutil.rmtree(os.path.join(PKG, "dist"), ignore_errors=True)
    run = subprocess.run([tsgo, "-p", PKG], capture_output=True, text=True)
    if run.returncode != 0:
        sys.exit(f"the package does not build:\n{run.stdout}{run.stderr}")
    # (the JavaScript once more, without its comments: a system mod ships its vendored copy, and the comments were a
    # fifth of it; the declarations keep theirs, for the editor)
    run = subprocess.run([tsgo, "-p", PKG, "--removeComments", "--declaration", "false"], capture_output=True, text=True)
    if run.returncode != 0:
        sys.exit(f"the package does not build without its comments:\n{run.stdout}{run.stderr}")
    # (declarations keep the sources' `./x.ts`: name the built `./x.js`, as the JavaScript does)
    for d in glob.glob(os.path.join(PKG, "dist", "**", "*.d.ts"), recursive=True):
        s = open(d, encoding="utf-8").read()
        n = re.sub(r'''(from\s*|import\s*\(\s*)(["'])(\.{1,2}/[^"']+)\.tsx?\2''', r"\1\2\3.js\2", s)
        if n != s:
            open(d, "w", encoding="utf-8").write(n)


def link():
    scope = os.path.join(MODS, "node_modules", "@longshot")
    os.makedirs(scope, exist_ok=True)
    at = os.path.join(scope, "campaign-lib")
    if not os.path.islink(at):
        os.symlink(os.path.relpath(PKG, scope), at)


def mods():
    """Every campaign system mod, a test's own mods before the mod whose test holds them."""
    found = [os.path.dirname(p) for p in glob.glob(os.path.join(MODS, "campaign-*", "**", "mod.toml"), recursive=True)]
    found = [d for d in found if "node_modules" not in d and "/vendor/" not in d]
    found.sort(key=lambda d: (-d.count(os.sep), d))
    return found


def imports_package(mod):
    for d in SOURCE_DIRS:
        for p in glob.glob(os.path.join(mod, d, "**", "*.ts*"), recursive=True):
            if NAME in open(p, encoding="utf-8").read():
                return True
    return os.path.isfile(os.path.join(mod, "vendor", "longshot-vendor.json"))


def stale(mod):
    """The vendored files of the package that differ from the build (a missing one counts)."""
    rec = os.path.join(mod, "vendor", "longshot-vendor.json")
    if not os.path.isfile(rec):
        return ["vendor/longshot-vendor.json"]
    out = []
    for p in json.load(open(rec, encoding="utf-8"))["packages"]:
        if p["name"] != NAME:
            continue
        here = os.path.join(mod, "vendor", f"{p['name']}@{p['version']}")
        for f in p["files"]:
            built, copy = os.path.join(PKG, f), os.path.join(here, f)
            if not os.path.isfile(built) or not os.path.isfile(copy):
                out.append(f)
                continue
            if hashlib.sha256(open(built, "rb").read()).digest() != hashlib.sha256(open(copy, "rb").read()).digest():
                out.append(f)
    return out


# (an import of the package, bare or vendored: `from "x"`, `import "x"`, `import("x")`)
SPEC = re.compile(r'''(\b(?:from|import)\s*\(?\s*)(["'])(?:@longshot/campaign-lib/|(?:\.{1,2}/)+vendor/@longshot/campaign-lib@[^/"']+/dist/)([^"']+?)(?:\.js)?\2''')


def own_files(mod):
    """The mod's scripts in src/ and test/, without those of a mod a test holds (a folder with its own mod.toml)."""
    for d in SOURCE_DIRS:
        for p in sorted(glob.glob(os.path.join(mod, d, "**", "*.ts*"), recursive=True)):
            q = os.path.dirname(p)
            while q != mod and not os.path.isfile(os.path.join(q, "mod.toml")):
                q = os.path.dirname(q)
            if q == mod:
                yield p


def copy_of(mod):
    """The mod's vendored copy of the package (vendor/@longshot/campaign-lib@<version>), or None."""
    rec = os.path.join(mod, "vendor", "longshot-vendor.json")
    if os.path.isfile(rec):
        for p in json.load(open(rec, encoding="utf-8"))["packages"]:
            if p["name"] == NAME:
                return os.path.join(mod, "vendor", f"{NAME}@{p['version']}")
    return None


def unbare(mod, write):
    """Every import of the package in the mod's files pointed at its vendored copy, from the file's own folder.

    `mod vendor` rewrites the imports a mod runs, but leaves as written one TypeScript drops (used for its types
    alone): that one would resolve only through game/mods/node_modules (made here, never committed), so a clean
    checkout's type check fails on it. Its declarations were vendored with the copy (each module's `.d.ts` and those
    they import): the import is pointed there. Returns the problems: one whose declarations are not in the copy, and,
    when not writing, one not yet pointed there."""
    here, out = copy_of(mod), []
    for p in own_files(mod):
        s = open(p, encoding="utf-8").read()
        if NAME not in s:
            continue

        def one(m):
            sub = m.group(3)
            if here is None or not os.path.isfile(os.path.join(here, "dist", sub + ".d.ts")):
                out.append(f"{os.path.relpath(p, ROOT)}: {NAME}/{sub}: not in the mod's vendored copy")
                return m.group(0)
            to = os.path.relpath(os.path.join(here, "dist", sub + ".js"), os.path.dirname(p)).replace(os.sep, "/")
            return f"{m.group(1)}{m.group(2)}{to if to.startswith('.') else './' + to}{m.group(2)}"

        n = SPEC.sub(one, s)
        if n != s:
            if write:
                open(p, "w", encoding="utf-8").write(n)
            else:
                out.append(f"{os.path.relpath(p, ROOT)}: an import of {NAME} not pointed at the mod's vendored copy")
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--check", action="store_true", help="fail if a mod's copy differs from the build")
    ap.add_argument("--builder")
    ap.add_argument("--tsgo")
    a = ap.parse_args()
    tsgo = a.tsgo or os.environ.get("TSGO") or shutil.which("tsgo")
    if not tsgo:
        sys.exit("no tsgo: pass --tsgo or set TSGO (npm's @typescript/native-preview)")
    local = os.path.join(ROOT, "build-linux", "longshot-builder")
    b = a.builder or os.environ.get("LONGSHOT_BUILDER") or (local if os.path.isfile(local) else shutil.which("longshot-builder"))
    if not b:
        sys.exit("no longshot-builder: pass --builder or set LONGSHOT_BUILDER")
    build(tsgo, b)
    link()
    users = [m for m in mods() if imports_package(m)]
    if a.check:
        bad = {os.path.relpath(m, ROOT): s for m in users if (s := stale(m))}
        for m, files in bad.items():
            print(f"{m}: vendored copy out of date: {', '.join(files)}")
        left = [x for m in users for x in unbare(m, False)]
        for x in left:
            print(x)
        if bad or left:
            sys.exit("run python3 -I game/campaign-lib/vendor.py")
        print(f"{len(users)} mods: their copies of {NAME} are the build's")
        return
    left = []
    for m in users:
        run = subprocess.run([b, "mod", "vendor", m], capture_output=True, text=True)
        if run.returncode != 0:
            sys.exit(f"{os.path.relpath(m, ROOT)}: mod vendor failed:\n{run.stdout}{run.stderr}")
        print(f"{os.path.relpath(m, ROOT)}: {run.stdout.strip().splitlines()[-1] if run.stdout.strip() else 'done'}")
        left += unbare(m, True)
    if left:
        sys.exit("\n".join(left) + "\nan import of the package whose declarations mod vendor did not copy (one TypeScript "
                 "drops, used for its types alone or not at all): import its types from a module that is vendored, or "
                 "drop it")


if __name__ == "__main__":
    main()
