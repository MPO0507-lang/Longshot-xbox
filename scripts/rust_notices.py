"""The licence notices of every Rust crate Longshot ships: the crates.io crates compiled into longshot-builder and into
the game's Rust (longshot-rs, the library the game links), for each platform a release is made for. A release makes the
notices file in its tree (`scripts/longshot_builder.py game-rust` runs this with --out assets/licenses/rust-crates.txt);
its builder's pack carries it, and each game folder gets it (data/licenses/rust-crates.txt). It is never committed: a
developer's builder carries none. Our own crates and the path crates of third_party/ (credited by their PROVENANCE.md)
are not in it; nor build scripts' and proc macros' crates, which run while building and are not in what ships.

    python -I scripts/rust_notices.py
        checks, as CI does on every pull request: for every crate, one branch of its licence expression that Longshot
        may ship (ALLOWED, below) is taken, and each licence of that branch has its text (one of the crate's own licence
        files, or, where it has none, the licence's standard text, scripts/licences/, with the crate's copyright line:
        COPYRIGHTS, or one found in its sources). Each crate that fails is named, with why
    python -I scripts/rust_notices.py --out <file>
        checks, then writes the notices to <file> when nothing failed (a failed check writes nothing)

The crates are what each release build compiles: `cargo tree -p <root> --target <platform>`, normal dependencies, no
proc macros, for each root and platform (their union), with Cargo.lock as it is (--locked). Their licence files are read
where cargo keeps the crates' sources (it fetches them when they are not there; offline, CARGO_NET_OFFLINE, a release
reads its vendored crates). Standard library only; no game data is involved.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

# (what ships Rust, as the release builds it: scripts/longshot_builder.py, `cargo build -p <root> --target <platform>`)
ROOTS = ["longshot-builder", "longshot-rs"]
# (the platforms releases are made for: tools.lock, docs/dev/reference/releases.md)
TARGETS = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-gnullvm"]

# The licences Longshot may ship in its programs, which are GPL-3.0 (LICENSE): permissive ones, each asking for its
# notice, which the file carries, and GPL-3.0 itself (Slint's crates are GPL-3.0-only or Slint's own licences: GPL-3.0 is
# the one taken). A crate's expression must have a branch of these alone: `A OR B` either, `A AND B` both. Another
# licence (GPL-2.0-only, which GPL-3.0 can't take, AGPL, a proprietary LicenseRef, or any not listed) fails: adding one is
# the project's decision, not a check's.
ALLOWED = {
    "0BSD", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "bzip2-1.0.6",
    "CC0-1.0", "CDLA-Permissive-2.0", "GPL-3.0-only", "GPL-3.0-or-later", "ISC", "MIT", "MIT-0", "Unicode-3.0",
    "Unicode-DFS-2016", "Unlicense", "Zlib",
}

# The standard texts, by SPDX id, for a licence a crate's package has no file of (GPL-3.0's is Longshot's own LICENSE).
STANDARD = {
    "MIT": "scripts/licences/MIT.txt",
    "Apache-2.0": "scripts/licences/Apache-2.0.txt",
    "BSL-1.0": "scripts/licences/BSL-1.0.txt",
    "GPL-3.0-only": "LICENSE",
}

# The copyright line of a crate that takes a standard text and whose package says none, by "name version", read from its
# upstream repository at that version (the address beside it: its tag, or the commit its package was published from).
# A crate needing one and having neither fails the check; a version changed needs its line read again.
COPYRIGHTS = {
    "base64-simd 0.8.0": ("Copyright (c) 2021 Nugine",
        "https://github.com/Nugine/simd/blob/v0.8.0/LICENSE"),
    "vsimd 0.8.0": ("Copyright (c) 2021 Nugine",
        "https://github.com/Nugine/simd/blob/v0.8.0/LICENSE"),
    "clipboard-win 5.4.3": ("No copyright line upstream (its LICENSE is the bare Boost text); its author: Douman <douman@gmx.se>",
        "https://github.com/DoumanAsh/clipboard-win/blob/ed27008ae5d1f10cfbb266de039f0fb35fd05a56/LICENSE"),
    "crc-catalog 2.5.0": ("Copyright (c) 2019 Akhil Velagapudi",
        "https://github.com/akhilles/crc-catalog/blob/2.5.0/LICENSES/MIT.txt"),
    "fast-glob 1.1.2": ("Copyright (c) 2025-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/fast-glob/blob/v1.1.2/LICENSE"),
    "lyon_algorithms 1.0.22": ("Copyright (c) 2013 Nicolas Silva",
        "https://github.com/nical/lyon/blob/db98d26a1a90076a7a894262dcb51117eef643c8/LICENSE-MIT"),
    "lyon_extra 1.1.0": ("Copyright (c) 2013 Nicolas Silva",
        "https://github.com/nical/lyon/blob/56219c95c658d4f39de7b190d98e57d5773ba241/LICENSE-MIT"),
    "lyon_geom 1.0.20": ("Copyright (c) 2013 Nicolas Silva",
        "https://github.com/nical/lyon/blob/db98d26a1a90076a7a894262dcb51117eef643c8/LICENSE-MIT"),
    "lyon_path 1.0.19": ("Copyright (c) 2013 Nicolas Silva",
        "https://github.com/nical/lyon/blob/56219c95c658d4f39de7b190d98e57d5773ba241/LICENSE-MIT"),
    "lyon_tessellation 1.0.20": ("Copyright (c) 2013 Nicolas Silva",
        "https://github.com/nical/lyon/blob/7fa75ea8eea36255cae2abcf709900b0c7a5c309/LICENSE-MIT"),
    "nodejs-built-in-modules 1.0.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/nodejs-built-in-modules/blob/nodejs-built-in-modules-v1.0.0/LICENSE"),
    "oxc-browserslist 5.0.1": ("Copyright (c) 2021-present Pig Fang",
        "https://github.com/oxc-project/oxc-browserslist/blob/oxc-browserslist-v5.0.1/LICENSE"),
    "oxc_allocator 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_ast 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_ast_visit 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_codegen 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_compat 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_data_structures 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_diagnostics 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_ecmascript 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_estree 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_isolated_declarations 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_jsdoc 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_parser 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_regular_expression 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_semantic 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_span 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_str 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_syntax 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_transformer 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_traverse 0.157.0": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc/blob/crates_v0.157.0/LICENSE"),
    "oxc_resolver 11.24.3": ("Copyright (c) 2024-present VoidZero Inc. & Contributors",
        "https://github.com/oxc-project/oxc-resolver/blob/v11.24.3/LICENSE"),
    "taffy 0.15.1": ("Copyright (c) 2018 Visly Inc.",
        "https://github.com/DioxusLabs/taffy/blob/v0.15.1/LICENSE"),
    "taffy 0.16.0": ("Copyright (c) 2018 Visly Inc.",
        "https://github.com/DioxusLabs/taffy/blob/v0.16.0/LICENSE"),
}

# What a licence file's words say it is (a file can be several: a crate's one LICENSE holding MIT and Apache-2.0).
KINDS = [
    ("Apache-2.0 WITH LLVM-exception", r"LLVM Exceptions"),
    ("Apache-2.0", r"Apache License"),
    ("MIT", r"Permission is hereby granted, free of charge"),
    ("MIT-0", r"Permission is hereby granted, free of charge"),
    ("BSD-3-Clause", r"Neither the name"),
    ("BSD-2-Clause", r"Redistribution and use in source and binary forms"),
    ("BSD-3-Clause", r"Redistribution and use in source and binary forms"),
    ("0BSD", r"Permission to use, copy, modify, and/or distribute this software for any"),
    ("ISC", r"Permission to use, copy, modify, and/or distribute this software for any|ISC License"),
    ("Zlib", r"This software is provided ['\"]as-is['\"]"),
    ("BSL-1.0", r"Boost Software License"),
    ("Unicode-3.0", r"UNICODE LICENSE|Unicode License"),
    ("Unicode-DFS-2016", r"UNICODE, INC\. LICENSE AGREEMENT|Unicode License"),
    ("Unlicense", r"This is free and unencumbered software"),
    ("CC0-1.0", r"CC0|Creative Commons Legal Code"),
    ("CDLA-Permissive-2.0", r"Community Data License Agreement"),
    ("GPL-3.0-only", r"GNU GENERAL PUBLIC LICENSE\s+Version 3"),
    ("GPL-3.0-or-later", r"GNU GENERAL PUBLIC LICENSE\s+Version 3"),
    ("bzip2-1.0.6", r"bzip2"),
]

NAMES = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)([-._].*)?$", re.I)
COPYRIGHT = re.compile(r"^\W*((?:Copyright|COPYRIGHT)\s*(?:(?:\([cC]\)|\u00a9)\s*(?:\d{4}|[A-Z])|\d{4}).*?)\s*$", re.M)


def cargo(root, *args):
    out = subprocess.run(["cargo", *args], cwd=root, capture_output=True, text=True, encoding="utf-8")
    if out.returncode != 0:
        sys.exit("cargo %s failed:\n%s" % (args[0], out.stderr))
    return out.stdout


def tree(root, package, target):
    """[(name, version)] of what `cargo build -p package --target target` links: its normal dependencies, no proc macro"""
    out = cargo(root, "tree", "--locked", "-p", package, "--target", target, "-e", "normal,no-proc-macro",
                "--prefix", "none", "--format", "{p}")
    return {(w[0], w[1].lstrip("v")) for w in (line.split() for line in out.splitlines()) if len(w) >= 2}


def branches(expr):
    """The expression as its branches, each a list of licences that must all hold (`A OR (B AND C)`: [[A], [B, C]]);
    None when it does not parse"""
    tokens = re.findall(r"\(|\)|[^\s()]+", expr.replace("/", " OR "))
    pos = 0

    def atom():
        nonlocal pos
        if tokens[pos] == "(":
            pos += 1
            v = disj()
            if tokens[pos] != ")":
                raise IndexError
            pos += 1
            return v
        if tokens[pos] in ("AND", "OR", "WITH", ")"):
            raise IndexError
        name = tokens[pos]
        pos += 1
        if pos < len(tokens) and tokens[pos] == "WITH":
            name += " WITH " + tokens[pos + 1]
            pos += 2
        return [[name]]

    def conj():
        nonlocal pos
        v = atom()
        while pos < len(tokens) and tokens[pos] == "AND":
            pos += 1
            right = atom()
            v = [a + b for a in v for b in right]
        return v

    def disj():
        nonlocal pos
        v = conj()
        while pos < len(tokens) and tokens[pos] == "OR":
            pos += 1
            v = v + conj()
        return v

    try:
        v = disj()
        return v if pos == len(tokens) else None
    except IndexError:
        return None


def satisfied(expr):
    """Whether the expression has a branch of ALLOWED licences alone"""
    return any(all(lic in ALLOWED for lic in b) for b in branches(expr) or [])


def clean(text):
    """A text as the file holds it: LF line ends, no space at a line's end, one newline at its end"""
    return "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").strip().split("\n")) + "\n"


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
            out.append((n, clean(f.read().decode("utf-8", "replace"))))
    return out


def kinds(text):
    """The licences a file's words say it is"""
    found = {lic for lic, words in KINDS if re.search(words, text, re.I)}
    if "BSD-3-Clause" in found and re.search(r"Neither the name", text, re.I):
        found.discard("BSD-2-Clause")
    return found


def copyright_of(pkg):
    """The crate's copyright line: COPYRIGHTS', else the first its sources write (its README, its library's first
    lines), or None"""
    known = COPYRIGHTS.get("%s %s" % (pkg["name"], pkg["version"]))
    if known:
        return "%s (%s)" % known
    top = os.path.dirname(pkg["manifest_path"])
    places = [(os.path.join(top, n), False) for n in sorted(os.listdir(top)) if n.lower().startswith("readme")]
    places += [(t["src_path"], True) for t in pkg.get("targets", []) if "lib" in t["kind"] or "rlib" in t["kind"]]
    for path, code in places:
        if os.path.isfile(path):
            with open(path, "rb") as f:
                head = f.read(1 << 16).decode("utf-8", "replace")
            if code:
                head = "\n".join(head.split("\n")[:40])
            m = COPYRIGHT.search(head)
            if m:
                return m.group(1)
    return None


def standard(root, lic):
    with open(os.path.join(root, STANDARD[lic]), encoding="utf-8") as f:
        return clean(f.read())


def choose(root, pkg, found):
    """The branch of the crate's licence taken, and for each licence of it the text that covers it: (licence, file name,
    text), a file of its own or the standard text; or why none can be taken"""
    lic = pkg.get("license") or ""
    alts = branches(lic) if lic else None
    if not alts:
        return None, "no licence in its Cargo.toml, or one that does not parse: %r" % lic
    allowed = [b for b in alts if all(x in ALLOWED for x in b)]
    if not allowed:
        return None, ("%s is no licence Longshot ships (scripts/rust_notices.py ALLOWED): that is the project's decision, "
                      "ask before adding it" % lic)
    own = [(n, t, kinds(t)) for n, t in found]
    why = []
    # (a branch its own files cover whole first; then one whose missing licences have standard texts)
    for want_own in (True, False):
        for b in allowed:
            cover, missing = [], []
            for x in b:
                mine = [(n, t) for n, t, k in own if x in k]
                if mine:
                    cover += [(x, n, t) for n, t in mine]
                elif not want_own and x in STANDARD:
                    cover.append((x, None, standard(root, x)))
                else:
                    missing.append(x)
            if not missing:
                return (b, cover), None
            why.append("%s (no text for %s)" % (" AND ".join(b), ", ".join(missing)))
    return None, "no branch of %s has a licence text: %s" % (lic, "; ".join(dict.fromkeys(why)))


def collect(root):
    meta = json.loads(cargo(root, "metadata", "--format-version", "1", "--locked"))
    pkgs = {(p["name"], p["version"]): p for p in meta["packages"]}
    linked = set()
    for r in ROOTS:
        for t in TARGETS:
            linked |= tree(root, r, t)
    # (crates.io's alone: ours and third_party/'s path crates have no source)
    return [pkgs[k] for k in sorted(linked) if k in pkgs and pkgs[k]["source"] is not None]


def render(root, crates):
    """The notices file, and the problems found (licences not ALLOWED, texts or copyright lines missing)"""
    problems = []
    rows, bodies, users = [], {}, {}

    def text_id(text, user):
        h = hashlib.sha256(text.encode("utf-8")).hexdigest()[:12]
        bodies.setdefault(h, text)
        users.setdefault(h, []).append(user)
        return h

    for p in crates:
        who = "%s %s" % (p["name"], p["version"])
        lic = p.get("license") or ""
        found = texts(p)
        taken, why = choose(root, p, found)
        if taken is None:
            problems.append("%s: %s" % (who, why))
            refs = []
        else:
            branch, cover = taken
            refs = []
            fallback = [x for x, n, _ in cover if n is None]
            line = copyright_of(p) if fallback else None
            if fallback and not line:
                problems.append("%s: takes %s's standard text, and neither COPYRIGHTS nor its sources give its copyright "
                                "line: add it to COPYRIGHTS from its repository at %s" % (who, ", ".join(fallback), p["version"]))
            for x, n, t in cover:
                if n is None:
                    refs.append("%s (%s's standard text: its package has none; %s)" % (
                        text_id(t, "%s (%s, standard text)" % (who, x)), x, line or "no copyright line"))
                else:
                    refs.append("%s (%s)" % (text_id(t, "%s (%s)" % (who, n)), n))
            # (its other licence files, NOTICE among them: kept with it)
            named = {n for _, n, _ in cover}
            for n, t in found:
                if n not in named:
                    refs.append("%s (%s)" % (text_id(t, "%s (%s)" % (who, n)), n))
            lic = "%s (taken: %s)" % (lic, " AND ".join(branch)) if " AND ".join(branch) != lic else lic
        src = p.get("repository") or "https://crates.io/crates/" + p["name"]
        rows.append("%s %s\n  licence: %s\n  source: %s\n  texts: %s\n" % (p["name"], p["version"], lic or "(none)", src,
                                                                         ", ".join(refs) or "(none)"))
    head = ("Rust crates in Longshot\n"
            "=======================\n\n"
            "The crates.io crates compiled into longshot-builder and the game's Rust, for the platforms a release is made\n"
            "for, with their licences (the one taken, where a crate offers a choice) and their licence texts (each text\n"
            "once, named by the start of its SHA-256; a text lists the crates that ship it). Longshot's own crates and the\n"
            "parts of third_party/ (their notices in their own folders, data/licenses/<part>/) are not here. Made by\n"
            "scripts/rust_notices.py from Cargo.lock: do not edit.\n\n"
            "%d crates\n\n" % len(crates))
    parts = [head, "Crates\n------\n\n", "\n".join(rows), "\nTexts\n-----\n"]
    for h in sorted(bodies):
        parts.append("\n==== %s: %s\n\n%s" % (h, ", ".join(users[h]), bodies[h]))
    return "".join(parts), problems


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", help="write the notices to this file when the check passes")
    ap.add_argument("--root", default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    a = ap.parse_args(argv)
    crates = collect(a.root)
    text, problems = render(a.root, crates)
    for p in problems:
        print("rust_notices: " + p, file=sys.stderr)
    if problems:
        print("rust_notices: %d of %d crates fail: nothing written" % (len({p.split(":")[0] for p in problems}), len(crates)),
              file=sys.stderr)
        return 1
    # (a failed check never gets here: a file a build would copy is whole and checked, or not there)
    if a.out:
        os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
        tmp = a.out + ".new"
        with open(tmp, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        os.replace(tmp, a.out)
        print("rust_notices: %s: the notices of %d crates (%d bytes)" % (a.out, len(crates), len(text.encode("utf-8"))))
    else:
        print("rust_notices: the %d crates Longshot ships all have a licence it may ship and their texts" % len(crates))
    return 0


if __name__ == "__main__":
    sys.exit(main())
