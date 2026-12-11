"""The mutants' verdict (tests/test.py run_verdict) and their output field (tests/tools/cuts.py)"""
import unittest
from unittest import mock

from tests.py.support import load

runner = load("tests/test.py", "ls_test_runner")
cuts = load("tests/tools/cuts.py", "ls_cuts")

WANT = r"GPU_CLOCK_MUTANT_CAUGHT: 17 compute units: not"


class RunVerdict(unittest.TestCase):
    def test_matching_output_and_a_normal_failure_is_a_catch(self):
        self.assertIsNone(runner.run_verdict(1, "FAIL ...\nGPU_CLOCK_MUTANT_CAUGHT: 17 compute units: not\n", WANT))

    def test_a_failure_without_its_output_is_no_catch(self):
        why = runner.run_verdict(1, "FAIL  another check\n", WANT)
        self.assertTrue(why.startswith("failed without its output"), why)

    def test_a_crash_is_no_catch_for_a_mutant_that_names_its_output(self):
        why = runner.run_verdict(-11, "GPU_CLOCK_MUTANT_CAUGHT: 17 compute units: not\n", WANT)
        self.assertEqual(why, "crashed (signal 11)")
        with mock.patch.object(runner.os, "name", "nt"):
            self.assertEqual(runner.run_verdict(0xC0000005, WANT, WANT), "crashed (0xC0000005)")
            self.assertEqual(runner.run_verdict(0x80000003, WANT, WANT), "crashed (0x80000003)")
            self.assertIsNone(runner.run_verdict(0xFFFFFFFF, "GPU_CLOCK_MUTANT_CAUGHT: 17 compute units: not", WANT))
            self.assertTrue(runner.run_verdict(3, "", WANT).startswith("failed without its output"))

    def test_a_mutant_without_output_is_caught_by_any_nonzero_status_as_before(self):
        self.assertIsNone(runner.run_verdict(-11, "", "-"))
        self.assertIsNone(runner.run_verdict(1, "", "-"))
        self.assertIsNone(runner.run_verdict(1, "", ""))   # (a row from before the output column)
        with mock.patch.object(runner.os, "name", "nt"):
            for status in (0xC0000005, 0xC0000409, 0x80000003, 0xFFFFFFFF, 3):
                self.assertIsNone(runner.run_verdict(status, "", "-"), hex(status))

    def test_a_pass_is_never_a_catch(self):
        self.assertEqual(runner.run_verdict(0, "", "-"), "PASSES")
        self.assertEqual(runner.run_verdict(0, "GPU_CLOCK_MUTANT_CAUGHT: 17 compute units: not", WANT), "PASSES")


class OutputField(unittest.TestCase):
    def test_quoted_for_cmake_or_none(self):
        self.assertEqual(cuts._cmake_output("c", {"name": "m"}), "-")
        self.assertEqual(cuts._cmake_output("c", {"name": "m", "output": r'a\.b "c" $d'}), r'a\\.b \"c\" \$d')

    def test_refused(self):
        for bad in ("", "a;b", "a\tb", "a\nb", "$<X>", "("):
            with self.subTest(bad=bad), self.assertRaises(SystemExit):
                cuts._cmake_output("c", {"name": "m", "output": bad})
        with self.assertRaises(SystemExit):   # (a build_fails mutant never runs)
            cuts._cmake_output("c", {"name": "m", "output": "x", "build_fails": True, "build_error": "y"})


if __name__ == "__main__":
    unittest.main()
