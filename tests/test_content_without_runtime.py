"""`content` builds without its `runtime` feature, as longshot-game's build script uses it.

longshot-game's build script depends on `content` with `default-features = false`: the formats alone, no host-sys (a
build script has no C host to link; tests/test_build_scripts_host.py). The modules behind `runtime` (layers, merge,
restbl, texts) are then left out, so a module that is always built may not name one of them. #3762's `plan::is_zs`
called `crate::merge::is_zs`, and every build from source stopped in longshot-game's build script with E0433 (could not
find `merge` in the crate root), fixed by #3769; until this check, no check built `content` without `runtime`.

The check builds the crate's library that way (`cargo check -p content --no-default-features --lib`).

Run: python -I tests/test_content_without_runtime.py
"""

import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class ContentWithoutRuntimeTest(unittest.TestCase):

    @unittest.skipUnless(shutil.which("cargo"), "no cargo")
    def test_content_builds_without_its_runtime_feature(self):
        r = subprocess.run(["cargo", "check", "-p", "content", "--no-default-features", "--lib", "--locked", "--offline",
                            "--message-format", "short"],
                           cwd=ROOT, capture_output=True, encoding="utf-8", errors="replace", timeout=1200)
        if r.returncode != 0 and "offline" in r.stderr and "error[" not in r.stderr:
            self.skipTest("the crates are not in cargo's cache (run cargo fetch)")
        errors = [l for l in r.stderr.splitlines() if "error" in l][:10]
        self.assertEqual(r.returncode, 0, "content does not build without `runtime` (as longshot-game's build script "
                         "builds it): a module always built names one behind the feature:\n" + "\n".join(errors))


if __name__ == "__main__":
    unittest.main()
