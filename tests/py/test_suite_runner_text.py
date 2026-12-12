"""tests/test.py reads its tools' output (cargo's here) as the UTF-8 they write, whatever the system's code page: on
Windows (cp1252) a byte it can't map stopped the Rust part before any test ran"""
import os
import sys
import tempfile
import types
import unittest
from pathlib import Path
from unittest import mock

from tests.py.support import load

runner = load("tests/test.py", "ls_test_runner_text")

# (Á is C3 81 in UTF-8: 0x81 has no character in cp1252; Δ has none of its own there)
METADATA = '{"packages": [{"name": "a", "description": "Á Δ"}], "workspace_members": [], "resolve": null}'


def fake_cargo(folder):
    """A cargo whose `metadata` prints METADATA as UTF-8 bytes"""
    script = Path(folder) / "cargo.py"
    script.write_text("import sys\nsys.stdout.buffer.write(%r.encode('utf-8'))\n" % METADATA, encoding="utf-8")
    if os.name == "nt":
        cargo = Path(folder) / "cargo.cmd"
        cargo.write_text('@"%s" -I "%s" %%*\n' % (sys.executable, script), encoding="utf-8")
    else:
        cargo = Path(folder) / "cargo"
        cargo.write_text('#!/bin/sh\nexec "%s" -I "%s" "$@"\n' % (sys.executable, script), encoding="utf-8")
        cargo.chmod(0o755)
    return str(cargo)


class RustPartReadsCargoAsUtf8(unittest.TestCase):
    def test_metadata_with_text_the_code_page_cannot_hold(self):
        with tempfile.TemporaryDirectory() as tmp:
            cargo = fake_cargo(tmp)
            a = types.SimpleNamespace(changed=True, base="origin/main", strict=False, R=None, coverage=False)
            results = []
            with mock.patch.object(runner, "which", lambda *names: cargo if "cargo" in names else None), \
                    mock.patch.object(runner, "changed_files", lambda base: set()):
                runner.run_rust(a, results)
        self.assertEqual([(r[0], r[1], r[3]) for r in results], [("Rust", "ok", "nothing changed")])


if __name__ == "__main__":
    unittest.main()
