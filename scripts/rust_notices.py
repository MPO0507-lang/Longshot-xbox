"""The licence notices of every Rust crate Longshot ships: the crates.io and git crates compiled into longshot-builder and
into the game's Rust (longshot-rs, the library the game links), for each platform a release is made for. Their notices
are in assets/licenses/rust-crates.txt, which the builder's pack carries and each game folder gets
(data/licenses/rust-crates.txt). Our own crates and the path crates of third_party/ (credited by their PROVENANCE.md) are
not in it; nor build scripts' and proc macros' crates, which run while building and are not in what ships.

    python -I scripts/rust_notices.py
        checks, as CI does: every crate's licence is one Longshot may ship (ALLOWED, below), each has its licence text
        (its package's, or, for one whose package has none, the licence's standard text, scripts/licences/, with its
        authors as Cargo.toml names them), and the file is what the crates make now. A crate added, updated or removed
        without writing the file again fails, naming it
    python -I scripts/rust_notices.py --write
        writes the file again (after a Cargo.lock change), then checks

It reads `cargo metadata` (Cargo.lock, --locked: nothing resolved anew) and each crate's licence files where cargo keeps
its sources (`cargo fetch --locked` first, when they are not there). Standard library only; no game data is involved.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

OUT = "assets/licenses/rust-crates.txt"
# (what ships Rust: the builder's program, and the game's library)
ROOTS = ["longshot-builder", "longshot-rs"]
# (the platforms releases are made for: tools.lock, docs/dev/reference/releases.md)
TARGETS = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-gnullvm"]

# The licences Longshot may ship in its programs, which are GPL-3.0 (LICENSE): permissive ones, each asking for its
# notice, which the file carries, and GPL-3.0 itself (Slint's crates are GPL-3.0-only or Slint's own licences: GPL-3.0 is
# the one taken). A crate's expression must be satisfiable with these alone: `A OR B` by either, `A AND B` by both.
# Another licence (GPL-2.0-only, which GPL-3.0 can't take, AGPL, a proprietary LicenseRef, or any not listed) fails:
# adding one is the project's decision, not a check's.
ALLOWED = {
    "0BSD", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "bzip2-1.0.6",
    "CC0-1.0", "CDLA-Permissive-2.0", "GPL-3.0-only", "GPL-3.0-or-later", "ISC", "MIT", "MIT-0", "Unicode-3.0",
    "Unicode-DFS-2016", "Unlicense", "Zlib",
}

# The standard texts of the licences of crates whose package carries no licence file, by SPDX id (GPL-3.0's is
# Longshot's own LICENSE). An expression's first such licence is the one shown.
STANDARD = {
    "MIT": "scripts/licences/MIT.txt",
    "Apache-2.0": "scripts/licences/Apache-2.0.txt",
    "BSL-1.0": "scripts/licences/BSL-1.0.txt",
    "GPL-3.0-only": "LICENSE",
}

NAMES = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)([-._].*)?$", re.I)


def metadata(root, target):
    out = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
                         cwd=root, capture_output=True, text=True, encoding="utf-8")
    if out.returncode != 0:
        sys.exit("cargo metadata failed:\n" + out.stderr)
    return json.loads(out.stdout)


def shipped(meta):
    """The packages (by id) linked into ROOTS' artifacts: their normal dependencies, all the way down; never a build
    script's or a proc macro's (they run while building)"""
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [p["id"] for p in meta["packages"] if p["name"] in ROOTS and p["source"] is None]
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            normal = any(k["kind"] is None for k in d["dep_kinds"])
            macro = any("proc-macro" in t["kind"] for t in pkgs[d["pkg"]]["targets"])
            if normal and not macro:
                todo.append(d["pkg"])
    return {i: pkgs[i] for i in seen}


def satisfied(expr):
    """Whether the SPDX expression can be met with ALLOWED alone (OR: either side; AND: both; parentheses)"""
    tokens = re.findall(r"\(|\)|[^\s()]+", expr.replace("/", " OR "))
    pos = 0

    def atom():
        nonlocal pos
        if tokens[pos] == "(":
            pos += 1
            v = disj()
            pos += 1
            return v
        name = tokens[pos]
        pos += 1
        if pos < len(tokens) and tokens[pos] == "WITH":
            name += " WITH " + tokens[pos + 1]
            pos += 2
        return name in ALLOWED

    def conj():
        nonlocal pos
        v = atom()
        while pos < len(tokens) and tokens[pos] == "AND":
            pos += 1
            v = atom() and v
        return v

    def disj():
        nonlocal pos
        v = conj()
        while pos < len(tokens) and tokens[pos] == "OR":
            pos += 1
            v = conj() or v
        return v

    try:
        return disj() and pos == len(tokens)
    except IndexError:
        return False


def texts(pkg):
    """[(file name, text)] of the crate's licence files: its `license-file`, and the files at its root named as licences are"""
    top = os.path.dirname(pkg["manifest_path"])
    names = sorted(n for n in os.listdir(top) if NAMES.match(n) and os.path.isfile(os.path.join(top, n)))
    if pkg.get("license_file"):
        own = os.path.relpath(os.path.join(top, pkg["license_file"]), top).replace(os.sep, "/")
        if own not in names:
            names.insert(0, own)
    out = []
    for n in names:
        with open(os.path.join(top, n), "rb") as f:
            out.append((n, f.read().decode("utf-8", "replace").replace("\r\n", "\n").strip() + "\n"))
    return out


def collect(root):
    crates = {}
    for t in TARGETS:
        for p in shipped(metadata(root, t)).values():
            if p["source"] is None:
                continue  # (ours, or a third_party/ path crate with its PROVENANCE.md)
            crates[(p["name"], p["version"])] = p
    return [crates[k] for k in sorted(crates)]


def standard(root, lic):
    """The SPDX id and standard text of the first licence of `lic` (an OR of them) that STANDARD has, or None"""
    for part in re.split(r"\s+OR\s+|/", lic.strip("() ")):
        part = part.strip("() ")
        if part in STANDARD:
            with open(os.path.join(root, STANDARD[part]), encoding="utf-8") as f:
                return part, f.read().replace("\r\n", "\n").strip() + "\n"
    return None


def render(root, crates):
    """The notices file, and the problems found (licences not ALLOWED, texts missing)"""
    problems = []
    rows, bodies, users = [], {}, {}
    for p in crates:
        who = "%s %s" % (p["name"], p["version"])
        lic = p.get("license") or ""
        if not lic:
            problems.append("%s: no licence in its Cargo.toml (name it in this script with its terms, or drop the crate)" % who)
        elif not satisfied(lic):
            problems.append("%s: %s is no licence Longshot ships (scripts/rust_notices.py ALLOWED): that is the "
                            "project's decision, ask before adding it" % (who, lic))
        found = texts(p)
        refs = []
        for name, text in found:
            h = hashlib.sha256(text.encode("utf-8")).hexdigest()[:12]
            bodies.setdefault(h, text)
            users.setdefault(h, []).append("%s (%s)" % (who, name))
            refs.append(h)
        if not found:
            std = standard(root, lic) if lic else None
            if std is None:
                problems.append("%s: its package has no licence file, and %s has no standard text in "
                                "scripts/rust_notices.py STANDARD" % (who, lic or "its licence"))
            else:
                h = hashlib.sha256(std[1].encode("utf-8")).hexdigest()[:12]
                bodies.setdefault(h, std[1])
                users.setdefault(h, []).append("%s (%s, standard text)" % (who, std[0]))
                authors = "; ".join(p.get("authors") or []) or "its authors"
                refs.append("%s (%s's standard text: its package has none; copyright: %s)" % (h, std[0], authors))
        src = p.get("repository") or "https://crates.io/crates/" + p["name"]
        rows.append("%s %s\n  licence: %s\n  source: %s\n  texts: %s\n" % (p["name"], p["version"], lic or "(none)", src,
                                                                         ", ".join(refs) or "(none)"))
    head = ("Rust crates in Longshot\n"
            "=======================\n\n"
            "The crates.io and git crates compiled into longshot-builder and the game's Rust, for the platforms a release\n"
            "is made for, with their licences and their licence texts (each text once, named by the start of its SHA-256;\n"
            "a text lists the crates that ship it). Longshot's own crates and the parts of third_party/ (their notices in\n"
            "their own folders, data/licenses/<part>/) are not here. Made by scripts/rust_notices.py from Cargo.lock: do\n"
            "not edit.\n\n"
            "%d crates\n\n" % len(crates))
    parts = [head, "Crates\n------\n\n", "\n".join(rows), "\nTexts\n-----\n"]
    for h in sorted(bodies):
        parts.append("\n==== %s: %s\n\n%s" % (h, ", ".join(users[h]), bodies[h]))
    return "".join(parts), problems


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--write", action="store_true", help="write the file again, then check")
    ap.add_argument("--root", default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    a = ap.parse_args()
    text, problems = render(a.root, collect(a.root))
    path = os.path.join(a.root, OUT)
    if a.write:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    try:
        with open(path, encoding="utf-8") as f:
            stale = f.read() != text
    except FileNotFoundError:
        stale = True
    if stale:
        problems.append("%s is not what the crates make now (a crate added, updated or removed): run python -I "
                        "scripts/rust_notices.py --write and commit it" % OUT)
    for p in problems:
        print("rust_notices: " + p, file=sys.stderr)
    if not problems:
        print("rust_notices: %s holds the notices of the crates Longshot ships" % OUT)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
