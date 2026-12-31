import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from unittest.mock import patch

from dependency_inventory import inventory, rust_notices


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

    @patch("dependency_inventory.SOURCES", {"Unicode-3.0": ("icu", "LICENSE")})
    def test_shared_terms_and_file_only_attributions(self):
        with tempfile.TemporaryDirectory() as directory:
            packages = []
            for name in ("icu", "other", "grammar"):
                root = Path(directory) / name
                root.mkdir()
                standalone = name == "grammar"
                (root / "LICENSE").write_text("Copyright author" if standalone else "Terms")
                packages.append(dict(self.package, name=name, manifest_path=str(root / "Cargo.toml"),
                                     source="registry+https://github.com/rust-lang/crates.io-index",
                                     license=None if standalone else "Unicode-3.0",
                                     license_file="LICENSE" if standalone else None))
            metadata = {"packages": packages}
            text = rust_notices(metadata)
            self.assertEqual(text.count("Terms"), 1)
            self.assertIn("Copyright author", text)
            self.assertIn("https://crates.io/crates/other/1", text)
            packages.reverse()
            self.assertEqual(text, rust_notices(metadata))
            (Path(directory) / "other/LICENSE").write_text("Additional attribution")
            with self.assertRaisesRegex(ValueError, "shared license"):
                rust_notices(metadata)

    @patch("dependency_inventory.SOURCES", {})
    def test_different_authors_are_not_lost_when_grouping_identical_terms(self):
        with tempfile.TemporaryDirectory() as directory:
            packages = []
            for name, author in (("a", "First"), ("b", "Second"), ("c", "First")):
                root = Path(directory) / name
                root.mkdir()
                (root / "LICENSE.txt").write_text(f"Copyright {author}")
                packages.append(dict(self.package, name=name, manifest_path=str(root / "Cargo.toml"),
                                     source="registry+https://github.com/rust-lang/crates.io-index",
                                     license="ISC"))
            text = rust_notices({"packages": packages})
            self.assertEqual(text.count("Copyright First"), 1)
            self.assertIn("Copyright Second", text)
            self.assertEqual(text.count("https://crates.io/"), 3)
            (root / "LICENSE-extra").write_text("Additional terms")
            with self.assertRaisesRegex(ValueError, "license files"):
                rust_notices({"packages": packages})

    @patch("dependency_inventory.SOURCES", {})
    def test_alternative_terms_extra_notices_and_missing_sources(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            registry = "registry+https://github.com/rust-lang/crates.io-index"
            package = dict(self.package, source=registry, license="MIT OR Apache-2.0",
                           manifest_path=str(root / "Cargo.toml"))
            rev = "a" * 40
            fork = dict(package, name="fork", manifest_path=str(root / "fork/Cargo.toml"),
                        source=f"git+https://github.com/wey-gu/zed?rev={rev}#{rev}")
            (root / "fork").mkdir()
            (root / "LICENSE-MIT").write_text("First terms")
            (root / "LICENSE-APACHE").write_text("Second terms")
            (root / "NOTICE").write_text("Extra attribution")
            packages = [package, fork]
            text = rust_notices({"packages": packages})
            for term in ("First terms", "Second terms", "Extra attribution"):
                self.assertIn(term, text)
            missing = text.split("without a root notice file")[1]
            self.assertIn(f"https://github.com/wey-gu/zed/tree/{rev}", missing)
            self.assertNotIn("example 1", missing)
            self.assertNotIn(directory, text)
            self.assertEqual(text, rust_notices({"packages": packages[::-1]}))
            fork["source"] = self.package["source"]
            with self.assertRaisesRegex(ValueError, "Review source"):
                rust_notices({"packages": packages})

    @patch("dependency_inventory.SOURCES", {})
    def test_upstream_notice_tracks_the_published_commit_and_bytes(self):
        with tempfile.TemporaryDirectory() as directory, patch(
            "dependency_inventory.UPSTREAM", Path(directory)
        ):
            root = Path(directory)
            pkg = dict(self.package, repository="https://github.com/example/repo",
                       manifest_path=str(root / "Cargo.toml"),
                       source="registry+https://github.com/rust-lang/crates.io-index")
            metadata = {"packages": [pkg]}
            vcs = root / ".cargo_vcs_info.json"
            rev = "a" * 40
            vcs.write_text(json.dumps({"git": {"sha1": rev}}))
            digest = hashlib.sha256(b"Attribution\n").hexdigest()
            path = root / f"{digest}.txt"
            path.write_bytes(b"Attribution\r\n")
            url = f"https://raw.githubusercontent.com/example/repo/{rev}/LICENSE"
            index = {"example 1": [url, digest]}
            self.assertIn("Attribution", rust_notices(metadata, index))
            pkg["repository"] += "/tree/main/crates/example"
            self.assertIn("Attribution", rust_notices(metadata, index))
            for suffix in ("../LICENSE", "LICENSE/../../main/LICENSE"):
                with self.assertRaisesRegex(ValueError, "upstream source"):
                    rust_notices(metadata, {"example 1": [url + suffix, digest]})
            partial = {"example 1": [url + ".md", digest, "partial"]}
            text = rust_notices(metadata, partial)
            self.assertIn("Attribution", text)
            self.assertIn("example 1", text.split("without a root notice file")[1])
            path.write_text("changed")
            with self.assertRaisesRegex(ValueError, "upstream notice"):
                rust_notices(metadata, index)
            vcs.write_text(json.dumps({"git": {"sha1": "b" * 40}}))
            with self.assertRaisesRegex(ValueError, "upstream source"):
                rust_notices(metadata, index)
            with self.assertRaisesRegex(ValueError, "obsolete"):
                rust_notices({"packages": []}, index)

    @patch("dependency_inventory.SOURCES", {})
    def test_efi_authors_contains_license_and_separate_contact_list(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            pkg = dict(self.package, name="r-efi",
                       source="registry+https://github.com/rust-lang/crates.io-index",
                       manifest_path=str(root / "Cargo.toml"))
            path = root / "AUTHORS"
            license_text = "AUTHORS-MIT:\nPermission is hereby granted\nCopyright (C) Example"
            path.write_text(license_text + "\nAUTHORS: (ordered alphabetically)\ncontact@example.org")
            result = rust_notices({"packages": [pkg]})
            self.assertIn(license_text, result)
            self.assertNotIn("contact@example.org", result)
            self.assertNotIn("additional review", result)
            path.write_text(license_text)
            with self.assertRaisesRegex(ValueError, "AUTHORS format"):
                rust_notices({"packages": [pkg]})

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
