"""Read-only audit of downloaded release assets. Never run an archive member."""

import argparse
import base64
import hashlib
import json
import plistlib
import re
import stat
import subprocess
import tarfile
import zipfile
from pathlib import Path
from xml.etree import ElementTree as ET

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
from publication import ROOT, SPARKLE, channel_for, feed_names, build_number


def require(condition, message):
    if not condition:
        raise ValueError(message)


def notice_texts(system, revision=None):
    paths = [
        "notices/Ghostty.txt",
        "notices/GPUI.txt",
        "notices/Rust.txt",
        "fonts/openmono/OFL.txt",
        "fonts/IoskeleyMono-OFL.txt",
        "icons/phosphor/LICENSE.txt",
        "icons/providers/LICENSE.lobehub.txt",
        "icons/providers/LICENSE.magpie.txt",
    ]
    if system == "macos":
        paths.append("notices/Sparkle.txt")
    if revision is not None:
        require(re.fullmatch(r"[0-9a-f]{40}", revision), "Expected a full release commit")
        return {
            path: subprocess.check_output(
                ["git", "cat-file", "blob", f"{revision}:assets/{path}"], cwd=ROOT
            )
            for path in paths
        }
    return {path: (ROOT / "assets" / path).read_bytes() for path in paths}


def check_notices(stream, system, revision=None):
    """Check the shipped CLI without executing it, including Windows CRLF builds."""
    missing = {}
    for path, content in notice_texts(system, revision).items():
        lf = content.replace(b"\r\n", b"\n")
        require(lf.strip(), f"Empty asset notice: {path}")
        missing[path] = (lf, lf.replace(b"\n", b"\r\n"))
    overlap = max(len(crlf) for _, crlf in missing.values()) - 1
    tail = b""
    while missing and (chunk := stream.read(1024 * 1024)):
        data = tail + chunk
        missing = {
            path: variants
            for path, variants in missing.items()
            if not any(text in data for text in variants)
        }
        tail = data[-overlap:]
    require(not missing, f"Missing {system} CLI notices: {', '.join(missing)}")


def check_machine(stream, system, arch):
    """Check the actual executable, independently of signed archive metadata."""
    header = stream.read(64)
    valid = False
    if len(header) == 64:
        if system == "linux":
            machine = {"x86_64": 62, "arm64": 183}[arch]
            valid = (
                header.startswith(b"\x7fELF\x02\x01\x01")
                and int.from_bytes(header[16:18], "little") in (2, 3)
                and int.from_bytes(header[18:20], "little") == machine
            )
        elif system == "macos":
            # The release workflow builds a thin 64-bit binary per target.
            cpu = {"x86_64": 0x01000007, "arm64": 0x0100000C}[arch]
            valid = (
                header.startswith(b"\xcf\xfa\xed\xfe")
                and int.from_bytes(header[4:8], "little") == cpu
                and int.from_bytes(header[12:16], "little") == 2
            )
        elif system == "windows" and header.startswith(b"MZ"):
            offset = int.from_bytes(header[60:64], "little")
            if len(header) <= offset <= 1024 * 1024:
                stream.read(offset - len(header))
                pe = stream.read(26)
                valid = (
                    arch == "x86_64"
                    and pe.startswith(b"PE\0\0\x64\x86")
                    and pe[24:26] == b"\x0b\x02"
                )
    require(valid, f"Executable architecture mismatch: {system}-{arch}")


def portable_members(entries, binaries):
    """Check con-update extraction limits before promoting a signed archive."""
    seen = set()
    expanded = 0
    for count, entry in enumerate(entries, 1):
        require(count <= 1024, "Portable archive has too many entries")
        if isinstance(entry, zipfile.ZipInfo):
            require(
                not stat.S_ISLNK(entry.external_attr >> 16), "Portable archive link"
            )
            if entry.is_dir():
                continue
            path, size = entry.filename, entry.file_size
        else:
            if entry.isdir():
                continue
            require(entry.isfile(), "Portable archive contains a non-file")
            path, size = entry.name, entry.size
        expanded += size
        require(expanded <= 2 * 1024**3, "Portable archive expansion limit")
        parts = path.split("/")
        require(
            len(path.encode()) <= 1024
            and "\\" not in path
            and ":" not in path
            and all(part not in ("", ".", "..") for part in parts),
            "Portable archive has an invalid path",
        )
        name = parts[-1]
        if name in binaries or name == "update.json":
            require(name not in seen, f"Portable archive duplicate: {name}")
            seen.add(name)
            limit = 16384 if name == "update.json" else 1024**3
            require(0 < size <= limit, f"Portable archive invalid size: {name}")


def audit(root, key, *, staged_tag=None, notice_commit=None):
    release = json.loads((root / "release.json").read_bytes())
    tag = release["tagName"]
    if staged_tag is not None:
        require(tag == staged_tag, "Unexpected staged release")
    version = tag[1:]
    channel = channel_for(tag)
    require(channel in {"stable", "beta"}, "Not an updater release")
    public = Ed25519PublicKey.from_public_bytes(base64.b64decode(key, validate=True))
    assets = {a["name"]: a for a in release["assets"]}
    require(len(assets) == len(release["assets"]), "Duplicate release asset")
    verified = {}
    for name in feed_names(channel):
        platform = name.removeprefix(channel + "-").removesuffix(".xml")
        system, arch = platform.split("-")
        mac = system == "macos"
        prefix = "con-Beta" if mac and channel == "beta" else "con"
        base = f"{prefix}-{version}-{platform}"
        ext = "dmg" if mac else "zip" if system == "windows" else "tar.gz"
        package = f"{base}.{ext}"
        if not mac:
            require(
                (root / package).stat().st_size <= 1024**3,
                "Portable archive download limit",
            )
        manifest = root / f"SHA256SUMS-{platform if mac else system}.txt"
        for filename in [package, base + ".zip"] if mac else [package]:
            entries = [
                line.split()
                for line in manifest.read_text().splitlines()
                if line.split() and line.split()[-1] == filename
            ]
            path = root / filename
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            require(
                len(entries) == 1
                and len(entries[0]) == 2
                and entries[0][0].lower() == digest,
                f"Bad manifest: {filename}",
            )
            require(
                assets[filename]["size"] == path.stat().st_size
                and assets[filename]["digest"] == "sha256:" + digest,
                f"GitHub digest mismatch: {filename}",
            )
        url = f"https://github.com/nowledge-co/con-terminal/releases/download/{tag}/{package}"
        items = ET.parse(root / name).findall("./channel/item")
        numbers = [build_number(item) for item in items]
        require(
            numbers and numbers == sorted(set(numbers), reverse=True),
            f"Build order: {name}",
        )
        if staged_tag is not None:
            require(len(items) == 1, f"Unexpected staged history: {name}")
        item = items[0]
        enc = item.find("enclosure")
        require(
            enc is not None
            and enc.get("url") == url
            and int(enc.get("length")) == assets[package]["size"],
            f"Wrong enclosure: {name}",
        )
        short = version.split("-")[0] if mac else version
        require(
            item.findtext(f"{{{SPARKLE}}}shortVersionString") == short,
            f"Version mismatch: {name}",
        )
        # Publication injects the exact-tag changelog after draft promotion.
        if staged_tag is None:
            require(
                version in (item.findtext("description") or ""),
                f"Missing notes: {name}",
            )
        signature = base64.b64decode(
            enc.attrib[f"{{{SPARKLE}}}edSignature"], validate=True
        )
        public.verify(signature, (root / package).read_bytes())
        if mac:
            app = prefix.replace("-", " ") + ".app/Contents/"
            with zipfile.ZipFile(root / (base + ".zip")) as z:
                info = plistlib.loads(z.read(app + "Info.plist"))
                for exe in ["con", "con-cli"]:
                    with z.open(app + "MacOS/" + exe) as stream:
                        check_machine(stream, system, arch)
                with z.open(app + "MacOS/con-cli") as cli:
                    check_notices(cli, system, notice_commit)
            expected = {
                "CFBundleIdentifier": "co.nowledge.con"
                + (".beta" if channel == "beta" else ""),
                "ConReleaseChannel": channel,
                "CFBundleVersion": str(numbers[0]),
                "CFBundleShortVersionString": short,
                "SUPublicEDKey": key,
                "SUFeedURL": "https://con-releases.nowledge.co/appcast/" + name,
            }
            require(
                all(info.get(k) == v for k, v in expected.items()),
                f"Bundle identity mismatch: {name}",
            )
        else:
            if system == "windows":
                with zipfile.ZipFile(root / package) as z:
                    binaries = ("con-app.exe", "con-cli.exe")
                    portable_members(z.infolist(), binaries)
                    for exe in binaries:
                        with z.open(exe) as stream:
                            check_machine(stream, system, arch)
                    with z.open("con-cli.exe") as cli:
                        check_notices(cli, system, notice_commit)
                    identity = json.loads(z.read("update.json"))
            else:
                with tarfile.open(root / package) as t:
                    binaries = ("con", "con-cli")
                    portable_members(t, binaries)
                    for exe in binaries:
                        entry = t.getmember(base + "/" + exe)
                        require(
                            entry.isfile() and entry.size > 0 and entry.mode & 0o111,
                            "Invalid Linux executable",
                        )
                        with t.extractfile(entry) as stream:
                            check_machine(stream, system, arch)
                    with t.extractfile(base + "/con-cli") as cli:
                        check_notices(cli, system, notice_commit)
                    identity = json.load(t.extractfile(base + "/update.json"))
            require(
                identity
                == dict(protocol=1, version=version, platform=system, arch=arch),
                f"Archive identity mismatch: {name}",
            )
        verified[platform] = numbers[0]
    return verified


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument(
        "--public-key",
        required=True,
        help="Trusted Sparkle public key from an existing installation",
    )
    parser.add_argument(
        "--staged-tag", help="Check a single-item feed before notes are injected"
    )
    parser.add_argument(
        "--notice-commit", help="Read required notice bytes from this verified release commit"
    )
    args = parser.parse_args()
    print(
        json.dumps(
            audit(args.directory, args.public_key, staged_tag=args.staged_tag,
                  notice_commit=args.notice_commit),
            sort_keys=True,
        )
    )
