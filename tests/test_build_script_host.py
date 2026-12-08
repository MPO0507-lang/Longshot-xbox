"""No build script links the host: nothing a build script is built with reaches host-sys, whose functions only the game
defines (host/game_host.h, as game/crates/host-sys/src/ffi.rs declares them).

A Windows (COFF) link reports every reference to a function no one defines, used or not, so a build script with host-sys
in its graph stops `cargo build -p longshot-rs` and `cargo test -p longshot-game` on Windows with `ld.lld: error:
undefined symbol: hos_...`. An ELF link drops the unused references with their sections, so a Linux build never shows
it. That is how longshot-game's build.rs, which makes the UI marks with content's PNG reader, stopped every Windows
build: game/crates/longshot-game/Cargo.toml took content with its default feature `runtime` (game/crates/content/Cargo.toml),
the part of content that reaches the host.

Read from `cargo tree`, which resolves a build script's features apart from the game's: the tree of what reaches
host-sys, over normal and build edges, in every package of the workspace, holds no build edge.

    python -I tests/test_build_script_host.py --cargo cargo
"""
import argparse
from pathlib import Path
import subprocess

RUN_ALL_ARGS = ["--cargo", "{cargo}"]
ROOT = Path(__file__).resolve().parents[1]
HOST = "host-sys"
BUILD = "[build-dependencies]"


def reverse_tree(cargo):
    """`cargo tree`'s inverted tree from host-sys over normal and build edges, a (column, text) a line: a package's name,
    or a section's heading, starts at the column after the tree's drawing"""
    run = subprocess.run([cargo, "tree", "--locked", "-q", "--workspace", "-e", "normal,build", "-i", HOST,
                          "--charset", "ascii"], cwd=ROOT, capture_output=True, text=True)
    assert run.returncode == 0, run.stderr
    lines = []
    for line in run.stdout.splitlines():
        text = line.lstrip("|`- ")
        if text:
            lines.append((len(line) - len(text), text.split(" (")[0]))
    return lines


def build_paths(lines):
    """Each build edge in the tree, as the build script's package and the packages from it down to host-sys"""
    found = []
    for i, (column, text) in enumerate(lines):
        if text != BUILD:
            continue
        # (a heading sits at its package's column; the package's dependents follow it, one level in)
        chain, want = [], column
        for up_column, up_text in reversed(lines[:i]):
            if up_column == want and not up_text.startswith("["):
                chain.append(up_text)
                want -= 4
                if want < 0:
                    break
        after = [t for c, t in lines[i + 1:i + 2] if c == column + 4]
        found.append((after[0] if after else "?", chain))
    return found


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--cargo", default="cargo")
    args = p.parse_args()
    lines = reverse_tree(args.cargo)
    assert lines and lines[0][0] == 0 and lines[0][1].startswith(HOST + " v"), lines[:1]
    paths = build_paths(lines)
    assert not paths, "a build script links the host (its functions are the game's: a Windows link stops):\n" + "\n".join(
        "  %s's build script: %s" % (script, " -> ".join(chain)) for script, chain in paths)
    print("ok: no build script reaches %s (%d packages in its reverse tree)" % (HOST, len(lines)))


if __name__ == "__main__":
    main()
