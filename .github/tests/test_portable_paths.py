"""Check every component, including files only used on other platforms."""
import re
import subprocess
import unittest

DEVICE = re.compile(r"(?:con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])", re.I)


def reserved(path):
    return any(DEVICE.fullmatch(part.split(".", 1)[0].rstrip(" "))
               for part in path.split("/"))


class PortablePaths(unittest.TestCase):
    def test_tracked_tree(self):
        paths = subprocess.check_output(["git", "ls-files", "-z"]).decode().split("\0")
        self.assertEqual([p for p in paths if reserved(p)], [])

    def test_device_with_extension(self):
        self.assertTrue(reserved("App/Con.icon/icon.json"))
        self.assertFalse(reserved("App/TerminalIcon.icon/icon.json"))
