# scripts/rust_notices.py, the Rust crates' licence notices, over fake crates in a temporary folder (no cargo, no network,
# no game): which crates ship, which licences pass, the branch taken and the texts each crate gets.
from tests.py.support import ROOT, load
import contextlib
import io
import json
import shutil
import tempfile
import unittest
from pathlib import Path

rn = load(ROOT / "scripts" / "rust_notices.py", "rust_notices")

MIT = "MIT License\n\nCopyright (c) 2020 Someone\n\nPermission is hereby granted, free of charge, to any person\n"
APACHE = "                              Apache License\n                        Version 2.0, January 2004\n"
BSD3 = ("Copyright (c) 2020 Someone\n\nRedistribution and use in source and binary forms, with or without\n"
        "3. Neither the name of the copyright holder nor the names of its contributors\n")


class Licences(unittest.TestCase):
    def test_an_expression_passes_only_with_licences_longshot_ships(self):
        for ok in ["MIT", "MIT OR Apache-2.0", "MIT/Apache-2.0", "(MIT OR Apache-2.0) AND Unicode-3.0",
                   "Apache-2.0 WITH LLVM-exception", "GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0",
                   "Zlib OR GPL-2.0-only"]:
            self.assertTrue(rn.satisfied(ok), ok)
        for bad in ["GPL-2.0-only", "AGPL-3.0-only", "LicenseRef-Proprietary", "MIT AND GPL-2.0-only", "", "MIT OR",
                    "(MIT", "MIT)"]:
            self.assertFalse(rn.satisfied(bad), bad)

    def test_an_expression_is_its_branches(self):
        self.assertEqual(rn.branches("(MIT OR Apache-2.0) AND Unicode-3.0"),
                         [["MIT", "Unicode-3.0"], ["Apache-2.0", "Unicode-3.0"]])
        self.assertEqual(rn.branches("MIT OR (Zlib AND ISC)"), [["MIT"], ["Zlib", "ISC"]])


class Crates(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix="rust-notices-"))
        self.addCleanup(shutil.rmtree, self.dir, True)

    def crate(self, name, licence, files=None, version="1.0.0"):
        top = self.dir / "registry" / ("%s-%s" % (name, version))
        (top / "src").mkdir(parents=True)
        (top / "Cargo.toml").write_text("[package]\n")
        (top / "src" / "lib.rs").write_text("//! A crate\n")
        for n, text in (files or {}).items():
            (top / n).write_text(text)
        return {"name": name, "version": version, "license": licence, "license_file": None, "repository": None,
                "manifest_path": str(top / "Cargo.toml"), "source": "registry",
                "targets": [{"kind": ["lib"], "src_path": str(top / "src" / "lib.rs")}]}

    def test_a_licence_longshot_may_not_ship_fails_naming_the_crate(self):
        planted = self.crate("planted", "GPL-2.0-only", {"LICENSE": "GNU GENERAL PUBLIC LICENSE\nVersion 2\n"})
        good = self.crate("good", "MIT", {"LICENSE-MIT": MIT})
        text, problems = rn.render(str(ROOT), [good, planted])
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("planted 1.0.0: GPL-2.0-only is no licence Longshot ships", problems[0])
        self.assertIn("good 1.0.0\n  licence: MIT\n", text)

    def test_a_branch_is_taken_whole_and_each_of_its_licences_needs_a_text(self):
        # (MIT has a standard text, BSD-3-Clause none: no branch can be taken)
        bare = self.crate("bare", "(MIT OR Apache-2.0) AND BSD-3-Clause", {"README.md": "Copyright (c) 2021 Someone\n"})
        _, problems = rn.render(str(ROOT), [bare])
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("no text for BSD-3-Clause", problems[0])
        # (its own BSD file: the branch is taken, MIT's standard text with its copyright line, the choice written down)
        whole = self.crate("whole", "(MIT OR Apache-2.0) AND BSD-3-Clause",
                           {"LICENSE-BSD": BSD3, "README.md": "Copyright (c) 2021 Someone\n"})
        text, problems = rn.render(str(ROOT), [whole])
        self.assertEqual(problems, [])
        self.assertIn("(taken: MIT AND BSD-3-Clause)", text)
        self.assertIn("MIT's standard text: its package has none; Copyright (c) 2021 Someone", text)

    def test_a_notice_alone_is_no_licence_text(self):
        only = self.crate("only", "ISC", {"NOTICE": "This product includes software by Someone.\n"})
        _, problems = rn.render(str(ROOT), [only])
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("no text for ISC", problems[0])
        # (MIT has a standard text, but no copyright line is known: still a failure, naming what to add)
        mit = self.crate("mit", "MIT", {"NOTICE": "This product includes software by Someone.\n"})
        _, problems = rn.render(str(ROOT), [mit])
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("COPYRIGHTS", problems[0])

    def test_each_text_is_written_once_and_without_spaces_at_line_ends(self):
        a = self.crate("a", "MIT OR Apache-2.0", {"LICENSE-MIT": MIT + "end   \n", "LICENSE-APACHE": APACHE})
        b = self.crate("b", "MIT", {"LICENSE": MIT + "end\n"})
        text, problems = rn.render(str(ROOT), [a, b])
        self.assertEqual(problems, [])
        self.assertEqual(text.count("Permission is hereby granted"), 1, "a text once")
        self.assertNotIn(" \n", text)

    def test_a_copyright_line_comes_from_the_table_for_its_version_alone(self):
        rn.COPYRIGHTS["tabled 2.0.0"] = ("Copyright (c) 2019 Upstream", "https://example.org/tabled/LICENSE")
        self.addCleanup(rn.COPYRIGHTS.pop, "tabled 2.0.0")
        text, problems = rn.render(str(ROOT), [self.crate("tabled", "MIT", version="2.0.0")])
        self.assertEqual(problems, [])
        self.assertIn("Copyright (c) 2019 Upstream (https://example.org/tabled/LICENSE)", text)
        _, problems = rn.render(str(ROOT), [self.crate("tabled", "MIT", version="2.0.1")])
        self.assertEqual(len(problems), 1, "another version: read again")

    def test_a_failed_check_writes_nothing(self):
        out = self.dir / "out" / "rust-crates.txt"
        bad = [self.crate("planted", "GPL-2.0-only", {"LICENSE": "GPL\n"})]
        good = [self.crate("good", "MIT", {"LICENSE": MIT})]
        orig = rn.collect
        self.addCleanup(setattr, rn, "collect", orig)
        for crates, code, written in [(bad, 1, False), (good, 0, True)]:
            rn.collect = lambda root, c=crates: c
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(rn.main(["--out", str(out), "--root", str(ROOT)]), code)
            self.assertEqual(out.exists(), written)

    def test_the_crates_are_each_roots_tree_per_platform_crates_io_alone(self):
        calls = []
        crates_io = "registry+https://github.com/rust-lang/crates.io-index"
        meta = {"packages": [
            {"name": "longshot-builder", "version": "0.1.0", "source": None},
            {"name": "serde", "version": "1.0.0", "source": crates_io},
            {"name": "winapi", "version": "0.3.9", "source": crates_io},
            {"name": "skia-bindings", "version": "0.1.0", "source": crates_io},
        ]}

        def cargo(root, *args):
            calls.append(args)
            if args[0] == "metadata":
                return json.dumps(meta)
            target = args[args.index("--target") + 1]
            lines = ["longshot-builder v0.1.0 (/checkout/builder)", "serde v1.0.0", "serde v1.0.0 (*)"]
            return "\n".join(lines + (["winapi v0.3.9"] if "windows" in target else [])) + "\n"

        orig = rn.cargo
        self.addCleanup(setattr, rn, "cargo", orig)
        rn.cargo = cargo
        got = [(p["name"], p["version"]) for p in rn.collect(str(ROOT))]
        self.assertEqual(got, [("serde", "1.0.0"), ("winapi", "0.3.9")], "skia, in no root's tree, is not shipped")
        trees = [c for c in calls if c[0] == "tree"]
        self.assertEqual(len(trees), len(rn.ROOTS) * len(rn.TARGETS))
        for c in trees:
            self.assertIn("normal,no-proc-macro", c)
            self.assertIn("--locked", c)


if __name__ == "__main__":
    unittest.main()
