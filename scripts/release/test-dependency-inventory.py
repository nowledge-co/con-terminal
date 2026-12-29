import json
import tempfile
import unittest
from pathlib import Path

from dependency_inventory import inventory


class InventoryTest(unittest.TestCase):
    def setUp(self):
        self.package = dict(
            name="example",
            version="1",
            license="MIT",
            license_file=None,
            source="git+https://private@example.org/pkg?token=private#" + "a" * 40,
        )

    def report(self):
        return inventory({"packages": [self.package], "workspace_members": []})[0]

    def test_pins_and_redacts(self):
        self.assertEqual(self.report()["revision"], "a" * 40)
        self.assertNotIn("private", json.dumps(self.report()))
        self.package["source"] = "git+https://example.org/pkg?branch=main"
        with self.assertRaisesRegex(ValueError, "revision"):
            self.report()

    def test_file_only_license(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.package.update(license=None, manifest_path=str(root / "Cargo.toml"))
            with self.assertRaisesRegex(ValueError, "missing license"):
                self.report()
            self.package["license_file"] = "LICENSE"
            path = root / "LICENSE"
            path.write_bytes(b"first")
            before = self.report()
            self.assertNotIn(directory, json.dumps(before))
            path.write_bytes(b"second")
            self.assertNotEqual(
                before["license_sha256"], self.report()["license_sha256"]
            )
            self.package["license_file"] = "../LICENSE"
            with self.assertRaises(ValueError):
                self.report()


if __name__ == "__main__":
    unittest.main()
