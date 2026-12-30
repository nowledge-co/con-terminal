"""Check the device build actually archived for TestFlight, including CI previews."""

import plistlib
import re
import sys
from pathlib import Path


def check(info):
    sdk = info.get("DTSDKName", "")
    match = re.fullmatch(r"iphoneos(\d+)(?:\.\d+)*", sdk)
    if not match or int(match[1]) < 27:
        raise ValueError(f"ITMS-90725: expected iOS SDK 27 or later, found {sdk!r}")
    if info.get("CFBundleIdentifier") != "co.nowledge.terminal.mobile":
        raise ValueError("Unexpected app in iOS archive")
    if info.get("MinimumOSVersion") != "17.0" or set(info.get("UIDeviceFamily", [])) != {1, 2}:
        raise ValueError("Expected support for iPhone and iPad starting at iOS 17.0")
    print(f"Verified {sdk} for iPhone and iPad, minimum OS 17.0")


if __name__ == "__main__":
    applications = Path(sys.argv[1]) / "Products/Applications"
    (plist,) = applications.glob("*.app/Info.plist")
    with plist.open("rb") as source:
        check(plistlib.load(source))
