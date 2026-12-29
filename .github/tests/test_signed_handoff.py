"""Check channel ordering without requiring a Mac or signing credentials."""

from pathlib import Path
import runpy
import unittest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts/macos/test-signed-roundtrip.py"
module = runpy.run_path(str(SCRIPT))
validate = module["validate_transition"]
Build = module["Build"]
PREVIOUS = Build((1, 0, 0), 264, "con-cli 1.0.0-beta.9", 9)


class SignedHandoff(unittest.TestCase):
    def test_stable_has_an_independent_build_counter(self):
        validate(PREVIOUS, Build((1, 0, 0), 1, "con-cli 1.0.0", 0), True)
        with self.assertRaisesRegex(RuntimeError, "downgrade"):
            validate(PREVIOUS, Build((0, 9, 0), 300, "con-cli 0.9.0", 0), True)

    def test_beta_requires_both_a_new_build_and_a_newer_version(self):
        validate(PREVIOUS, Build((1, 0, 0), 265, "con-cli 1.0.0-beta.10", 10), False)
        with self.assertRaisesRegex(RuntimeError, "newer Beta"):
            validate(PREVIOUS, Build((1, 0, 0), 265, "con-cli 1.0.0-beta.8", 8), False)
        with self.assertRaisesRegex(RuntimeError, "build numbers"):
            validate(
                PREVIOUS, Build((1, 0, 0), 264, "con-cli 1.0.0-beta.10", 10), False
            )
