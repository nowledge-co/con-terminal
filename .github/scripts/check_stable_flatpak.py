"""Admit only the current, published Stable version to the serialized Flatpak job."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts/release"))
from publication import feed_names, stable_version


def validate(pages, repo, tag, release):
    if (not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag)
            or release["tagName"] != tag or release["isDraft"] or release["isPrerelease"]):
        raise ValueError("Expected a published Stable release")
    version = tag[1:]
    for name in feed_names("stable"):
        item = ET.parse(pages / "appcast" / name).find("./channel/item")
        platform = name.removeprefix("stable-").removesuffix(".xml")
        suffix = {"linux": "tar.gz", "macos": "dmg", "windows": "zip"}[platform.split("-")[0]]
        url = f"https://github.com/{repo}/releases/download/{tag}/con-{version}-{platform}.{suffix}"
        if (item is None or ".".join(map(str, stable_version(item))) != version
                or item.find("enclosure") is None or item.find("enclosure").get("url") != url):
            raise ValueError(f"{tag} is not current in {name}")


if __name__ == "__main__":
    tag = os.environ["GITHUB_REF_NAME"]
    repo = os.environ["GITHUB_REPOSITORY"]
    release = json.loads(subprocess.check_output([
        "gh", "release", "view", tag, "--repo", repo, "--json", "tagName,isDraft,isPrerelease"
    ]))
    pages = Path("published")
    validate(pages, repo, tag, release)
    marker = pages / "flatpak-stable-tag"
    done = marker.is_file() and marker.read_text().strip() == tag
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print(f"published={str(done).lower()}", file=output)
