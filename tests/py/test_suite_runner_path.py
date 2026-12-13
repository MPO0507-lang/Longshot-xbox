"""tests/test.py finds the checkout's own llvm-mingw on Windows: a machine whose only clang is the one the checkout
downloads runs `mise run test` without adding tools/llvm-mingw/bin to PATH by hand"""
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tests.py.support import load

runner = load("tests/test.py", "ls_test_runner_path")


class BundledLlvmPath(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.bin = self.root / "tools" / "llvm-mingw" / "bin"

    def add(self, windows=True, which=None, exe=True):
        if exe:
            self.bin.mkdir(parents=True)
            (self.bin / "clang++.exe").write_text("")
        env = {"PATH": "x"}
        with mock.patch.object(runner.shutil, "which", return_value=which):
            runner.add_bundled_llvm(env, self.root, windows)
        return env["PATH"]

    def test_prepended_when_clang_is_not_on_path(self):
        self.assertEqual(self.add(), str(self.bin) + os.pathsep + "x")

    def test_left_alone_when_clang_is_on_path(self):
        self.assertEqual(self.add(which="/usr/bin/clang++"), "x")

    def test_left_alone_off_windows(self):
        self.assertEqual(self.add(windows=False), "x")

    def test_left_alone_without_the_bundled_clang(self):
        self.assertEqual(self.add(exe=False), "x")
