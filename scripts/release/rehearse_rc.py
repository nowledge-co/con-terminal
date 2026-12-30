"""Rehearse RC naming, signing and feed isolation using disposable bytes."""

import argparse
import base64
import copy
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path
from xml.etree import ElementTree as ET

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.exceptions import InvalidSignature
from publication import SPARKLE, ROOT, channel_for, feed_names, merge_feed
from release_notes import render


def rehearse(tag):
    match = re.fullmatch(
        r"v((?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*))-rc\.([1-9][0-9]*)",
        tag,
    )
    if not match:
        raise ValueError("Expected vX.Y.Z-rc.N")
    try:
        channel_for(tag)
    except ValueError:
        pass
    else:
        raise ValueError("RC unexpectedly accepted by public finalizer")
    version, build = match.groups()
    key = Ed25519PrivateKey.generate()
    artifacts = []
    expected = {
        "rc-macos-arm64.xml", "rc-macos-x86_64.xml",
        "rc-linux-arm64.xml", "rc-linux-x86_64.xml", "rc-windows-x86_64.xml",
    }
    feeds = feed_names("rc")
    if set(feeds) != expected or len(feeds) != len(expected):
        raise ValueError("RC feeds must be isolated and cover all desktop targets")
    with tempfile.TemporaryDirectory(prefix="con-rc-") as work:
        for feed in feeds:
            platform = feed[3:-4]
            mac = platform.startswith("macos")
            suffix = (
                "dmg" if mac else "zip" if platform.startswith("windows") else "tar.gz"
            )
            name = f"con-RC-{tag[1:]}-{platform}.{suffix}"
            url = "https://example.invalid/" + name
            payload = os.urandom(32) + name.encode()
            signature = base64.b64encode(key.sign(payload)).decode()
            path = Path(work) / feed
            subprocess.run(
                ["bash", str(ROOT / "scripts/sparkle/update-appcast.sh")],
                check=True,
                cwd=work,
                stdout=subprocess.DEVNULL,
                env=dict(
                    PATH=os.environ["PATH"],
                    APPCAST_FILE=str(path),
                    APPCAST_TITLE="con RC",
                    APPCAST_LINK="https://example.invalid/",
                    ITEM_TITLE=tag,
                    ITEM_VERSION=build,
                    ITEM_SHORT_VERSION=version if mac else tag[1:],
                    ITEM_URL=url,
                    ITEM_LENGTH=str(len(payload)),
                    ITEM_SIGNATURE=signature,
                    ITEM_MIN_OS="10.15.7" if mac else "0.0.0",
                ),
            )
            tree = ET.parse(path)
            item = tree.find("./channel/item")
            short = version if mac else tag[1:]
            if (
                item.findtext(f"{{{SPARKLE}}}version") != build
                or item.findtext(f"{{{SPARKLE}}}shortVersionString") != short
                or item.findtext("title") != tag
            ):
                raise ValueError("RC version mismatch")
            enc = item.find("enclosure")
            if enc.get("url") != url or int(enc.get("length")) != len(payload):
                raise ValueError("Bad enclosure")
            sig = base64.b64decode(
                enc.attrib[f"{{{SPARKLE}}}edSignature"], validate=True
            )
            public = key.public_key()
            public.verify(sig, payload)
            try:
                public.verify(sig, payload + b"x")
            except InvalidSignature:
                pass
            else:
                raise ValueError("Corrupt payload accepted")
            ET.SubElement(item, "description").text = render(
                f"## {tag}\n- Isolated rehearsal\n## v1.0.0\n- Adjacent entry", tag
            )
            merged, _ = merge_feed(tree, tree)
            notes = merged.findtext("./channel/item/description")
            if (
                len(merged.findall("./channel/item")) != 1
                or "Isolated rehearsal" not in notes
                or "Adjacent entry" in notes
            ):
                raise ValueError("Feed replay or notes mismatch")
            # A replay with changed bytes must fail even with a valid signature.
            conflicting = copy.deepcopy(tree)
            other = conflicting.find("./channel/item/enclosure")
            other.set(f"{{{SPARKLE}}}edSignature", base64.b64encode(key.sign(payload[::-1])).decode())
            try:
                merge_feed(merged, conflicting)
            except ValueError as error:
                if "Conflicting enclosure" not in str(error):
                    raise
            else:
                raise ValueError("RC replay overwrote an existing build")
            artifacts.append(name)
    return artifacts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    print(json.dumps(rehearse(parser.parse_args().tag), indent=2))
