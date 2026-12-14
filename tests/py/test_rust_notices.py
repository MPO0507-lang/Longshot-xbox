# scripts/rust_notices.py, the Rust crates' licence notices, over fake crates in a temporary folder (no cargo, no network,
# no game): which crates ship, which licences pass, the texts each crate gets.
from tests.py.support import ROOT, load
import shutil
import tempfile
import unittest
from pathlib import Path

rn = load(ROOT / "scripts" / "rust_notices.py", "rust_notices")


class Licences(unittest.TestCase):
    def test_an_expression_passes_only_with_licences_longshot_ships(self):
        for ok in ["MIT", "MIT OR Apache-2.0", "MIT/Apache-2.0", "(MIT OR Apache-2.0) AND Unicode-3.0",
                   "Apache-2.0 WITH LLVM-exception", "GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0", "Zlib OR GPL-2.0-only"]:
            self.assertTrue(rn.satisfied(ok), ok)
        for bad in ["GPL-2.0-only", "AGPL-3.0-only", "LicenseRef-Proprietary", "MIT AND GPL-2.0-only", "", "MIT OR",
                    "(MIT"]:
            self.assertFalse(rn.satisfied(bad), bad)


class Crates(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix="rust-notices-"))
        self.addCleanup(shutil.rmtree, self.dir, True)

    def crate(self, name, licence, files=None, authors=("A. Author",)):
        top = self.dir / "registry" / name
        top.mkdir(parents=True)
        (top / "Cargo.toml").write_text("[package]\n")
        for n, text in (files or {}).items():
            (top / n).write_text(text)
        return {"name": name, "version": "1.0.0", "license": licence, "license_file": None, "repository": None,
                "authors": list(authors), "manifest_path": str(top / "Cargo.toml"), "source": "registry"}

    def test_a_licence_longshot_may_not_ship_fails_naming_the_crate(self):
        planted = self.crate("planted", "GPL-2.0-only", {"LICENSE": "GPL-2.0 text\n"})
        good = self.crate("good", "MIT", {"LICENSE-MIT": "MIT text\n"})
        text, problems = rn.render(str(ROOT), [good, planted])
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("planted 1.0.0: GPL-2.0-only is no licence Longshot ships", problems[0])
        self.assertIn("good 1.0.0\n  licence: MIT\n", text)

    def test_each_text_is_written_once_and_a_crate_without_one_gets_its_licences_standard_text(self):
        a = self.crate("a", "MIT OR Apache-2.0", {"LICENSE-MIT": "same\n", "LICENSE-APACHE": "apache\n"})
        b = self.crate("b", "MIT", {"LICENSE": "same\n"})
        bare = self.crate("bare", "Apache-2.0 OR MIT", authors=("Some One <one@example.org>",))
        text, problems = rn.render(str(ROOT), [a, b, bare])
        self.assertEqual(problems, [])
        self.assertEqual(text.count("\nsame\n"), 1, "a text once")
        self.assertIn("a 1.0.0 (LICENSE-MIT), b 1.0.0 (LICENSE)", text)
        self.assertIn("Apache-2.0's standard text: its package has none; copyright: Some One <one@example.org>", text)
        self.assertIn("Apache License", text)

    def test_a_crate_with_no_text_and_no_standard_one_fails(self):
        _, problems = rn.render(str(ROOT), [self.crate("bare", "ISC")])
        self.assertEqual(len(problems), 1)
        self.assertIn("bare 1.0.0: its package has no licence file", problems[0])

    def test_only_normal_dependencies_ship_never_a_build_scripts_or_a_proc_macro(self):
        def pkg(i, name, kind="lib", source="registry"):
            return {"id": i, "name": name, "source": source, "targets": [{"kind": [kind]}]}

        def dep(i, kind=None):
            return {"pkg": i, "dep_kinds": [{"kind": kind}]}

        meta = {
            "packages": [pkg("root", "longshot-builder", "bin", None), pkg("lib", "lib"), pkg("deep", "deep"),
                         pkg("build", "build"), pkg("macro", "macro", "proc-macro"), pkg("macro-dep", "macro-dep"),
                         pkg("dev", "dev")],
            "resolve": {"nodes": [
                {"id": "root", "deps": [dep("lib"), dep("build", "build"), dep("macro"), dep("dev", "dev")]},
                {"id": "lib", "deps": [dep("deep")]},
                {"id": "deep", "deps": []}, {"id": "build", "deps": []}, {"id": "dev", "deps": []},
                {"id": "macro", "deps": [dep("macro-dep")]}, {"id": "macro-dep", "deps": []},
            ]},
        }
        self.assertEqual(sorted(rn.shipped(meta)), ["deep", "lib", "root"])


if __name__ == "__main__":
    unittest.main()
