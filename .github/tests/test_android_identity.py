import importlib.util
import os
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "android_feed", Path(__file__).resolve().parents[2] / "mobile/scripts/android-feed.py"
)
feed = importlib.util.module_from_spec(spec)
spec.loader.exec_module(feed)


@patch.dict(os.environ, ANDROID_HOME="/sdk")
class AndroidIdentity(unittest.TestCase):
    signer = f"Signer #1 certificate SHA-256 digest: {feed.SIGNER}\n"
    package = "package: name='co.nowledge.terminal.mobile' versionCode='252' versionName='0.1.0' sdkVersion='26'"

    def verify(self, signer, package):
        with patch.object(subprocess, "check_output", side_effect=[signer, package]):
            feed.verify_identity("con-mobile.apk", "0.1.0", 252)

    def test_matching_release(self):
        self.verify(self.signer, self.package)

    def test_unexpected_signers(self):
        for report in ("", self.signer.replace(feed.SIGNER, "0" * 64), self.signer * 2):
            with self.subTest(report=report), self.assertRaisesRegex(ValueError, "signer"):
                self.verify(report, self.package)

    def test_wrong_release(self):
        for old, new in (("252", "251"), ("0.1.0", "0.2.0"), ("mobile", "mobile.debug")):
            with self.subTest(old=old), self.assertRaisesRegex(ValueError, "reservation"):
                self.verify(self.signer, self.package.replace(old, new))
