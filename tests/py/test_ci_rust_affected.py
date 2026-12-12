"""scripts/ci_rust_affected.py, ci.yml's rust job on a ready pull request: a changed file's package and what depends on
it, the packages that name a non-Rust file, the whole workspace for what every crate builds with; and ci.yml's side.
cargo's metadata is made up here."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "ci_rust_affected.py"
CI = (ROOT / ".forgejo" / "workflows" / "ci.yml").read_text(encoding="utf-8")
sys.path.insert(0, str(ROOT / "scripts"))
import ci_rust_affected as ra  # noqa: E402

# (name: (folder, its dependencies, a member of the workspace))
PACKAGES = {
    "a64": ("builder/crates/a64", [], True), "lift": ("builder/crates/lift", ["a64"], True),
    "longshot-builder": ("builder/crates/longshot-builder", ["lift", "release"], True),
    "release": ("builder/crates/release", [], True), "guest": ("game/crates/guest", [], True),
    "api": ("game/crates/api", ["guest", "renhdrum"], True), "modtool": ("game/crates/modtool", ["api"], True),
    "cloth": ("game/crates/cloth", [], True), "longshot-game": ("game/crates/longshot-game", ["api", "cloth"], True),
    "renhdrum": ("game/crates/renhdrum", [], False),   # (a path dependency, not a member)
    "nested": ("game/crates/api/nested", [], True),    # (a package inside another's folder)
    "build-core": ("builder/crates/build-core", [], True), "build-compile": ("builder/crates/build-compile", ["build-core"], True),
    "build-driver": ("builder/crates/build-driver", ["build-compile"], True), "game-sites": ("game/crates/game-sites", [], True),
    "build-assets": ("builder/crates/build-assets", [], True),
}
MEMBERS = {n for n, (_, _, m) in PACKAGES.items() if m}


def metadata(root):
    ids = {n: "path+file://%s/%s#%s@0.1.0" % (root, d, n) for n, (d, _, _) in PACKAGES.items()}
    packages = [{"id": ids[n], "name": n, "source": None, "manifest_path": "%s/%s/Cargo.toml" % (root, d)}
                for n, (d, _, _) in PACKAGES.items()]
    packages.append({"id": "registry+serde", "name": "serde", "source": "registry+https://crates.io",
                     "manifest_path": "/registry/serde/Cargo.toml"})
    nodes = [{"id": ids[n], "deps": [{"pkg": ids[d]} for d in deps] + [{"pkg": "registry+serde"}]}
             for n, (_, deps, _) in PACKAGES.items()]
    return {"packages": packages, "workspace_members": [ids[n] for n in MEMBERS], "resolve": {"nodes": nodes}}


class Affected(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="ci-rust-affected-")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        for d, _, _ in PACKAGES.values():
            (self.root / d / "src").mkdir(parents=True, exist_ok=True)
            (self.root / d / "Cargo.toml").write_text("[package]\n", encoding="utf-8")
            (self.root / d / "src" / "lib.rs").write_text("pub fn f() {}\n", encoding="utf-8")
        # (release's include_str! of a script's file, modtool's read of the docs' examples, longshot-game's test fixture)
        self.write("builder/crates/release/src/trust.rs", 'const K: &str = include_str!("../../../../scripts/release_keys.json");\n')
        self.write("game/crates/modtool/src/init.rs", 'let examples = root.join("../../../docs/modding/examples");\n')
        self.write("game/crates/longshot-game/src/av.rs", '// see the docs/dev notes\nconst F: &str = "tests/fixtures/av1-4.webm";\n')
        # (#[path] and include! of another package's .rs: that file is compiled by both)
        self.write("builder/crates/a64/src/client.rs", '#[path = "../../../../game/crates/cloth/src/simd.rs"]\nmod simd;\n')
        self.write("builder/crates/release/src/gen.rs",
                   'include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game/crates/guest/src/table.rs"));\n')
        # (build-core's build script reads the switch table, as the real one does)
        self.write("builder/crates/build-core/build.rs",
                   'let path = manifest.join("../../../gpu/vk/switches.def");\nprintln!("cargo:rerun-if-changed={}", path.display());\n')
        self.ws = ra.Workspace(metadata(self.root), self.root)

    def write(self, rel, text):
        (self.root / rel).write_text(text, encoding="utf-8")

    def pick(self, *files):
        whole, members, _ = ra.affected(self.ws, list(files))
        return whole, members

    def test_packages(self):
        for files, want in [
            (["builder/crates/a64/src/lib.rs"], {"a64", "lift", "longshot-builder"}),
            (["builder/crates/longshot-builder/src/main.rs"], {"longshot-builder"}),
            (["game/crates/guest/src/lib.rs"], {"guest", "api", "modtool", "longshot-game"}),
            (["game/crates/api/nested/src/lib.rs"], {"nested"}),   # (the deepest folder owns a file)
            (["game/crates/api/src/lib.rs"], {"api", "modtool", "longshot-game"}),
            (["game/crates/renhdrum/src/lib.rs"], {"api", "modtool", "longshot-game"}),   # (its users, not itself)
            (["docs/dev/reference/ci.md", "website/index.html", "tests/test_x.py", "README.md",
              ".forgejo/workflows/pr-description.yml", "scripts/dev.py", "docs/dev/setup.md"], set()),
            (["scripts/release_keys.json"], {"release", "longshot-builder"}),
            (["docs/modding/examples/hello/mod.toml"], {"modtool"}),
            (["tests/fixtures/av1-4.webm"], {"longshot-game"}),
            (["game/crates/cloth/src/simd.rs"], {"cloth", "longshot-game", "a64", "lift", "longshot-builder"}),
            (["game/crates/guest/src/table.rs"], {"guest", "api", "modtool", "longshot-game", "release", "longshot-builder"}),
            (["game/crates/cloth/src/lib.rs"], {"cloth", "longshot-game"}),   # (a name in a comment or string: no compile)
        ]:
            self.assertEqual(self.pick(*files), (False, want), files)

    def test_the_whole_workspace(self):
        for f in ("Cargo.lock", "Cargo.toml", ".cargo/config.toml", "mise.toml", "rust-toolchain.toml", "tools.lock",
                  ".forgejo/workflows/ci.yml", "scripts/ci_rust_affected.py", "scripts/linux/ci_setup.sh",
                  ".config/nextest.toml"):
            self.assertEqual(self.pick("game/crates/cloth/src/lib.rs", f), (True, MEMBERS), f)
        for f in ("assets/longshot.png", "third_party/zstd/lib.c", "game/game.h", "builder/rt/a64_rt.c", "longshot.txt"):
            self.assertEqual(self.pick(f), (True, MEMBERS), f)   # (in no package, outside the soft places: unknown)
        self.assertTrue(self.pick()[0])   # (no files known)

    def test_the_checks_and_the_docs_select_none(self):
        # (C/C++ checks, their cuts and CMake, the Python tests, docs: no package reads them)
        for f in ("gpu/vk/tests/prepare/prepare_stall_watchdog.cpp", "host/tests/fs/cuts.toml", "host/tests/fs/tests.cmake",
                  "host/tests/crash/record.cpp", "tests/CMakeLists.txt", "tests/support/check.h", "tests/py/test_x.py",
                  "docs/dev/reference/ci.md", "docs/modding/api.md", "CONTRIBUTING.md", "gpu/PROVENANCE.md"):
            self.assertEqual(self.pick(f), (False, set()), f)

    def test_the_switch_table_selects_its_readers(self):
        # (named by build-core's build script, and in gpu/vk, which build-compile, build-driver and game-sites walk)
        self.assertEqual(self.pick("gpu/vk/switches.def"), (False, {"build-core", "build-compile", "build-driver"}))

    def test_the_walked_folders_select_their_walkers(self):
        for f, want in [
            ("gpu/vk/vk_draw.cpp", {"build-compile", "build-driver", "game-sites"}),
            ("gpu/vk/settings/upscaler.h", {"build-compile", "build-driver"}),
            ("host/hos_main.c", {"build-compile", "build-driver", "game-sites"}),   # (build-driver: build-compile's user)
            ("tests/support/oracles/prompts_base.h", {"build-assets"}),
        ]:
            self.assertEqual(self.pick(f), (False, want), f)

    def test_the_outputs(self):
        self.assertEqual(ra.outputs(False, {"modtool", "api", "cloth"}),
                         {"whole": "false", "packages": "api cloth", "modtool": "true", "cloth": "true",
                          "filter": "package(=api) | package(=cloth)"})
        self.assertEqual(ra.outputs(False, set())["filter"], "")

    def run_script(self, files, **kw):
        (self.root / "files").write_bytes(files)
        r = subprocess.run([sys.executable, "-I", str(SCRIPT), "--metadata", str(self.root / "meta.json"), "--root",
                            str(self.root), "--files-from", str(self.root / "files")], capture_output=True,
                           env=dict(os.environ, GITHUB_OUTPUT=str(self.root / "gh")), **kw)
        self.assertEqual(r.returncode, 0, r.stderr)
        return r, (self.root / "gh").read_bytes().decode().splitlines()

    def test_the_command_line(self):
        (self.root / "meta.json").write_text(json.dumps(metadata(self.root)), encoding="utf-8")
        _, gh = self.run_script(b"builder/crates/a64/src/lib.rs\ndocs/x.md\n")
        for line in ("whole=false", "packages=a64 lift longshot-builder", "modtool=false"):
            self.assertIn(line, gh)
        (self.root / "gh").unlink()   # (NUL-separated as git diff -z writes them, names as they are)
        _, gh = self.run_script("docs/x.md\0game/crates/cloth/src/lib.rs\0docs/caf\u00e9 notes.md\0docs/two\nlines\u2028.md\0"
                                .encode())
        self.assertIn("packages=cloth longshot-game", gh)
        r, _ = self.run_script(b"docs/x.md\0game/crates/cloth/src/a\r.rs\0")   # (a carriage return kept)
        self.assertIn(b"game/crates/cloth/src/a\r.rs: cloth", r.stdout)


def job(name):
    return re.search(r"(?ms)^  %s:\n(.*?)(?=^  [\w-]+:\n)" % name, CI).group(1)


class Workflow(unittest.TestCase):
    def test_a_cargo_cache_is_written_by_a_run_that_succeeded_alone(self):
        # (a record of source hashes beside a failed build would date files back that were never built)
        writes = [st for st in re.split(r"(?m)^      - ", CI)
                  if "ci_source_times.py record" in st or ("cache/save@" in st and re.search(r"key: cargo-", st))]
        self.assertGreaterEqual(len(writes), 8)
        for st in writes:
            # (main's, or a pull request's own on a runner that had none of main's: success() either way)
            if "github.event_name == 'pull_request'" in st:
                self.assertIn("if: ${{ success() && github.event_name == 'pull_request' && matrix.part == 1 && steps.cargo-cache.outputs.cache-matched-key == '' }}", st, st[:200])
            else:
                self.assertIn("if: ${{ success() && needs.plan.outputs.save == 'true'", st, st[:200])
            if "matrix" in job("rust") and st in job("rust"):   # (the rust job's two parts: part 1 alone writes)
                self.assertIn("matrix.part == 1 && ", st, st[:200])

    def test_the_rust_job(self):
        rust, quick = job("rust"), job("quick")
        for n in ('git diff --name-only --no-renames -z "$merge_base" HEAD', "scripts/ci_merge_base.sh",
                  "AFFECTED: ${{ github.event_name == 'pull_request' && needs.plan.outputs.tier == 'full' }}",
                  "python3 -I scripts/ci_rust_affected.py --files-from", "steps.affected.outputs.cloth == 'true'",
                  'cargo nextest run --profile ci --workspace --exclude modtool --locked --no-fail-fast --no-tests=warn -E "$FILTER"',
                  'if [ "$MODTOOL" = true ]; then cargo nextest run --profile ci -p modtool'):
            self.assertIn(n, rust)
        self.assertNotIn("cargo nextest run --profile ci -p ", rust.replace("cargo nextest run --profile ci -p modtool", ""))
        self.assertNotIn("cargo clippy", rust)   # (the workspace is checked once a push, by quick)
        # (two parts: the workspace's tests and the single checks in part 1, modtool's in part 2)
        self.assertIn("      matrix:\n        part: [1, 2]\n", rust)
        self.assertIn('if [ "$PART" = 2 ]; then', rust)
        for step in ("The generated files", "Doc tests", "The content library without its runtime",
                     "The cloth kernels at x86-64-v2 and x86-64", "The synthetic game, end to end"):
            st = re.search(r"- name: %s\n        if: (.*)" % re.escape(step), rust).group(1)
            self.assertIn("matrix.part == 1", st, step)
        self.assertIn("name: rust-${{ matrix.part }}-logs-", rust)
        self.assertNotIn("cargo check", quick)
        self.assertIn("cargo clippy --workspace --exclude modtool --all-targets --locked -- -D warnings", quick)
        self.assertIn("cargo clippy -p modtool --all-targets --locked -- -D warnings", quick)


if __name__ == "__main__":
    unittest.main()
