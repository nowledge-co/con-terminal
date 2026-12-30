import runpy
import unittest
from pathlib import Path

check = runpy.run_path(str(Path(__file__).resolve().parents[2] / "mobile/scripts/check-ios-archive.py"))["check"]


class IOSArchive(unittest.TestCase):
    app = dict(DTSDKName="iphoneos27.0", MinimumOSVersion="17.0",
               CFBundleIdentifier="co.nowledge.terminal.mobile", UIDeviceFamily=[1, 2])

    def test_supported_device_sdks(self):
        for sdk in ("iphoneos27.0", "iphoneos27.3", "iphoneos28.0"):
            check(dict(self.app, DTSDKName=sdk))

    def test_old_or_nondevice_build(self):
        for sdk in ("iphoneos26.5", "iphonesimulator27.3", "", "iphoneos27.beta"):
            with self.subTest(sdk=sdk), self.assertRaisesRegex(ValueError, "ITMS-90725"):
                check(dict(self.app, DTSDKName=sdk))

    def test_sdk_upgrade_preserves_installed_device_support(self):
        for change in (dict(MinimumOSVersion="27.0"), dict(UIDeviceFamily=[1]),
                       dict(CFBundleIdentifier="other.app")):
            with self.subTest(change=change), self.assertRaises(ValueError):
                check(dict(self.app, **change))
