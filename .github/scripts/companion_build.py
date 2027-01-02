"""Reserve one build for both stores, including retries of the same release."""

import os
import re
import subprocess
from pathlib import Path


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def stable_needs_build(sha):
    # A reservation alone does not mean either store received a build.
    tags = git("tag", "--sort=-version:refname", "--list", "companions-delivered-*")
    for tag in tags.splitlines():
        if not re.fullmatch(r"companions-delivered-[1-9]\d*", tag):
            continue
        base = git("rev-parse", f"refs/tags/{tag}^{{commit}}")
        # Reject late reconciliation of an older desktop release.
        if git("merge-base", base, sha) != base:
            print("Skipping an older or diverged Stable release")
            return False
        # Keep in sync with mobile/scripts/bundle-terminal-assets.py.
        return bool(git(
            "diff", "--name-only", base, sha, "--",
            "mobile/ios", "mobile/android", "mobile/scripts",
            "assets/fonts/openmono", "assets/icons/agents", "assets/icons/phosphor",
            "assets/icons/providers/LICENSE.lobehub.txt",
            "crates/con-remote/web/*.png", "crates/con-remote/web/*.webp",
        ))
    return True


def reserve(key, sha):
    if not re.fullmatch(r"(?:v\d+\.\d+\.\d+(?:-beta\.\d+)?|manual-\d+)", key):
        raise ValueError("invalid mobile release key")
    if not re.fullmatch("[0-9a-f]{40}", sha):
        raise ValueError("expected a commit SHA")
    # One immutable annotated tag per number. Its subject identifies retries
    # even when two releases use the same source. Never rewrite a reservation.
    for _ in range(5):
        git(
            "fetch",
            "--quiet",
            "--no-tags",
            "origin",
            "refs/tags/companion-build-*:refs/tags/companion-build-*",
            "refs/tags/android-build-*:refs/tags/android-build-*",
        )
        highest = 251  # last shared desktop build before independent numbering
        tags = git(
            "for-each-ref",
            "--format=%(refname:lstrip=2) %(objecttype) %(*objectname) %(subject)",
            "refs/tags/companion-build-*",
            "refs/tags/android-build-*",
        )
        for line in tags.splitlines():
            match = re.fullmatch(r"(android|companion)-build-(\d+) (.*)", line)
            if not match:
                continue
            kind, number, info = match.groups()
            highest = max(highest, int(number))
            if kind == "companion" and info.endswith(" " + key):
                if info != f"tag {sha} {key}":
                    raise ValueError("release source changed")
                return int(number)
        number = highest + 1
        if number > 2_100_000_000:
            raise ValueError("Android versionCode exhausted")
        name = f"companion-build-{number}"
        # Construct the object without installing a local ref. A losing
        # publisher can then fetch the winner without clobbering local tags.
        ident = git(
            "-c",
            "user.name=github-actions[bot]",
            "-c",
            "user.email=41898282+github-actions[bot]@users.noreply.github.com",
            "var",
            "GIT_COMMITTER_IDENT",
        )
        tag = f"object {sha}\ntype commit\ntag {name}\ntagger {ident}\n\n{key}\n"
        oid = subprocess.check_output(["git", "mktag"], input=tag, text=True).strip()
        result = subprocess.run(["git", "push", "origin", f"{oid}:refs/tags/{name}"])
        if result.returncode == 0:
            return number
    raise RuntimeError("could not reserve a companion build")


if __name__ == "__main__":
    key, sha = os.environ["RELEASE_KEY"], os.environ["SOURCE_SHA"]
    if re.fullmatch(r"v\d+\.\d+\.\d+", key) and not stable_needs_build(sha):
        print("No new native companion inputs to publish")
        raise SystemExit(0)
    number = reserve(key, sha)
    with Path(os.environ["GITHUB_OUTPUT"]).open("a") as out:
        print(f"build={number}", file=out)
