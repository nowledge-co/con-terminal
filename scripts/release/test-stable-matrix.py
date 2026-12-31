"""Exercise the desktop archive auditor with disposable signed release fixtures."""

import base64
import gzip
import hashlib
import io
import json
import os
import plistlib
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile
from pathlib import Path
from xml.etree import ElementTree as ET

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

from audit_bundle import audit, check_notices, notice_texts
from publication import ROOT, SPARKLE, feed_names, merge_feed
from release_notes import render


def header(system, arch):
    if system == "linux":
        machine = 62 if arch == "x86_64" else 183
        return b"\x7fELF\x02\x01\x01".ljust(16, b"\0") + bytes([3, 0, machine, 0]) + bytes(44)
    if system == "macos":
        cpu = 7 if arch == "x86_64" else 12
        return b"\xcf\xfa\xed\xfe" + bytes([cpu, 0, 0, 1, 0, 0, 0, 0, 2]) + bytes(51)
    machine = b"\x64\x86" if arch == "x86_64" else b"\x64\xaa"
    return b"MZ" + bytes(58) + bytes([64, 0, 0, 0]) + b"PE\0\0" + machine + bytes(18) + b"\x0b\x02"


def encoded(data):
    return base64.b64encode(data).decode("ascii")


# Keep the expected platform matrix independent of the finalizer.
BUILDS = {
    "macos-arm64": 51,
    "macos-x86_64": 51,
    "linux-arm64": 23,
    "linux-x86_64": 23,
    "windows-x86_64": 12,
}


class StableMatrix(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.key = Ed25519PrivateKey.generate()
        self.public = encoded(self.key.public_key().public_bytes_raw())

    def package(self, platform, version, build, wrong_identity, extra=None):
        system, arch = platform.split("-")
        base = f"con-{version}-{platform}"
        notices = notice_texts(system)
        if extra == platform:
            del notices[
                "notices/Sparkle.txt" if system == "macos" else "notices/Ghostty.txt"
            ]
        cli = b"\0".join(notices.values())
        if system == "windows":
            cli = cli.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
        other = "x86_64" if arch == "arm64" else "arm64"
        app = header(system, other if extra == (platform, "app") else arch)
        cli = header(system, other if extra == (platform, "cli") else arch) + cli
        files = []
        if system == "macos":
            info = dict(
                CFBundleIdentifier="co.nowledge.con",
                ConReleaseChannel="beta" if wrong_identity else "stable",
                CFBundleVersion=str(build),
                CFBundleShortVersionString=version,
                SUPublicEDKey=self.public,
                SUFeedURL=f"https://con-releases.nowledge.co/appcast/stable-{platform}.xml",
            )
            dmg = self.root / (base + ".dmg")
            dmg.write_bytes(b"fixture only " + base.encode())
            files.append(dmg)
            bundle = self.root / (base + ".zip")
            with zipfile.ZipFile(bundle, "w") as z:
                z.writestr("con.app/Contents/Info.plist", plistlib.dumps(info))
                for exe in ("con", "con-cli"):
                    z.writestr(
                        "con.app/Contents/MacOS/" + exe,
                        cli if exe == "con-cli" else app,
                    )
        else:
            identity = json.dumps(
                dict(
                    protocol=1,
                    platform=system,
                    arch="wrong" if wrong_identity else arch,
                    version=version,
                )
            ).encode()
            if system == "windows":
                bundle = self.root / (base + ".zip")
                with zipfile.ZipFile(bundle, "w") as z:
                    z.writestr(zipfile.ZipInfo("con-app.exe"), app)
                    z.writestr(zipfile.ZipInfo("con-cli.exe"), cli)
                    z.writestr(zipfile.ZipInfo("update.json"), identity)
                    if extra == "duplicate":
                        z.writestr("extras/con-cli.exe", b"second copy")
            else:
                bundle = self.root / (base + ".tar.gz")
                with (
                    gzip.GzipFile(bundle, "wb", mtime=0) as stream,
                    tarfile.open(fileobj=stream, mode="w") as tar,
                ):
                    for name, content in (
                        ("con", app),
                        ("con-cli", cli),
                        ("update.json", identity),
                    ):
                        member = tarfile.TarInfo(base + "/" + name)
                        member.size = len(content)
                        member.mode = 0o644 if name == "update.json" else 0o755
                        tar.addfile(member, io.BytesIO(content))
                    if extra == "link":
                        link = tarfile.TarInfo(base + "/documentation")
                        link.type = tarfile.SYMTYPE
                        link.linkname = "README.md"
                        tar.addfile(link)
        files.append(bundle)
        return files

    def stage(self, patch, wrong_identity=None, extra=None):
        version = f"1.0.{patch}"
        tag = "v" + version
        assets = []
        manifests = {}
        for platform, initial in BUILDS.items():
            build = initial + patch
            files = self.package(
                platform, version, build, platform == wrong_identity, extra
            )
            group = platform if platform.startswith("macos") else platform.split("-")[0]
            for path in files:
                data = path.read_bytes()
                sha = hashlib.sha256(data).hexdigest()
                manifests.setdefault(group, []).append(f"{sha}  {path.name}")
                assets.append(
                    dict(name=path.name, size=len(data), digest="sha256:" + sha)
                )
            package = files[0]
            payload = package.read_bytes()
            feed = self.root / f"stable-{platform}.xml"
            old = ET.parse(feed) if feed.exists() else None
            feed.unlink(missing_ok=True)
            url = f"https://github.com/nowledge-co/con-terminal/releases/download/{tag}/{package.name}"
            subprocess.run(
                ["bash", ROOT / "scripts/sparkle/update-appcast.sh"],
                cwd=self.root,
                check=True,
                stdout=subprocess.DEVNULL,
                env=dict(
                    PATH=os.environ["PATH"],
                    APPCAST_FILE=str(feed),
                    APPCAST_TITLE="con",
                    APPCAST_LINK="https://example.invalid/",
                    ITEM_TITLE=tag,
                    ITEM_VERSION=str(build),
                    ITEM_SHORT_VERSION=version,
                    ITEM_URL=url,
                    ITEM_LENGTH=str(len(payload)),
                    ITEM_SIGNATURE=encoded(self.key.sign(payload)),
                ),
            )
            tree = ET.parse(feed)
            item = tree.find("./channel/item")
            ET.SubElement(item, "description").text = render(
                f"## {tag}\n- Patch {patch}", tag
            )
            merged, current = merge_feed(old, tree)
            self.assertTrue(current)
            merged.write(feed, encoding="utf-8")
        for group, entries in manifests.items():
            (self.root / f"SHA256SUMS-{group}.txt").write_text(
                "\n".join(entries) + "\n"
            )
        self.assertEqual((len(assets), len(manifests)), (7, 4))
        (self.root / "release.json").write_text(
            json.dumps(dict(tagName=tag, assets=assets))
        )

    def test_first_release_patch_and_replay(self):
        for patch in (0, 1, 1):
            self.stage(patch)
            expected = {name: n + patch for name, n in BUILDS.items()}
            self.assertEqual(audit(self.root, self.public), expected)
            for name in feed_names("stable"):
                items = ET.parse(self.root / name).findall("./channel/item")
                self.assertEqual(len(items), patch + 1)

    def test_matching_metadata_cannot_hide_wrong_executable_architecture(self):
        for target in ("macos-arm64", "linux-x86_64", "windows-x86_64"):
            for role in ("app", "cli"):
                with self.subTest(target=target, role=role):
                    self.stage(0, extra=(target, role))
                    with self.assertRaisesRegex(ValueError, "architecture mismatch"):
                        audit(self.root, self.public)
                    for name in feed_names("stable"):
                        (self.root / name).unlink()

    def test_valid_signatures_do_not_override_wrong_package_identity(self):
        for target in ("macos-arm64", "linux-arm64", "windows-x86_64"):
            with self.subTest(target=target):
                self.stage(0, target)
                with self.assertRaisesRegex(ValueError, "identity mismatch"):
                    audit(self.root, self.public)
                for name in feed_names("stable"):
                    (self.root / name).unlink()

    def test_draft_must_match_tag_and_have_only_one_item(self):
        self.stage(0)
        for name in feed_names("stable"):
            path = self.root / name
            tree = ET.parse(path)
            item = tree.find("./channel/item")
            item.remove(item.find("description"))
            tree.write(path)
        self.assertEqual(audit(self.root, self.public, staged_tag="v1.0.0"), BUILDS)
        with self.assertRaisesRegex(ValueError, "Missing notes"):
            audit(self.root, self.public)
        with self.assertRaisesRegex(ValueError, "Unexpected staged release"):
            audit(self.root, self.public, staged_tag="v1.0.1")
        self.stage(1)
        with self.assertRaisesRegex(ValueError, "Unexpected staged history"):
            audit(self.root, self.public, staged_tag="v1.0.1")

    def test_replayed_release_reads_notices_from_the_original_commit(self):
        self.stage(0)
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)
            def git(*args):
                return subprocess.check_output(["git", *args], cwd=repo, text=True).strip()

            git("init", "-q")
            for path, content in notice_texts("macos").items():
                dest = repo / "assets" / path
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(content)
            git("add", "assets")
            git("-c", "user.name=Fixture", "-c", "user.email=test@example.org",
                "commit", "-qm", "Release")
            commit = git("rev-parse", "HEAD")
            (repo / "assets/notices/Rust.txt").write_text("Future attribution")
            with patch("audit_bundle.ROOT", repo):
                self.assertEqual(audit(self.root, self.public, notice_commit=commit), BUILDS)
                with self.assertRaisesRegex(ValueError, "Rust.txt"):
                    audit(self.root, self.public)
                with self.assertRaisesRegex(ValueError, "full release commit"):
                    notice_texts("linux", "main")

    def test_signed_portable_package_must_be_installable(self):
        for patch, case in enumerate(("duplicate", "link")):
            with self.subTest(case=case):
                self.stage(patch, extra=case)
                with self.assertRaisesRegex(ValueError, "Portable archive"):
                    audit(self.root, self.public)

    def test_missing_rust_terms_in_binary_only_cli(self):
        for system in ("macos", "windows", "linux"):
            notices = notice_texts(system)
            del notices["notices/Rust.txt"]
            with self.subTest(system=system), self.assertRaisesRegex(ValueError, "Rust.txt"):
                check_notices(io.BytesIO(b"\0".join(notices.values())), system)

    def test_signed_package_missing_a_runtime_notice(self):
        for patch, platform in enumerate(BUILDS):
            with self.subTest(platform=platform):
                self.stage(patch, extra=platform)
                with self.assertRaisesRegex(ValueError, "CLI notices"):
                    audit(self.root, self.public)

    def test_wrong_platform_signature(self):
        self.stage(0)
        path = self.root / "stable-linux-arm64.xml"
        tree = ET.parse(path)
        signature = f"{{{SPARKLE}}}edSignature"
        other = ET.parse(self.root / "stable-linux-x86_64.xml")
        tree.find("./channel/item/enclosure").set(
            signature, other.find("./channel/item/enclosure").get(signature)
        )
        tree.write(path)
        with self.assertRaises(InvalidSignature):
            audit(self.root, self.public)


if __name__ == "__main__":
    unittest.main()
