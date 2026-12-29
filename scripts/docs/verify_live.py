"""Verify a single, complete public deployment, independent of release feeds."""
import concurrent.futures
import hashlib
import json
import re
import subprocess
import time
import urllib.request

SITE = "https://con.nowledge.co"
REPO = "nowledge-co/con-terminal"


def git(*args):
    return subprocess.check_output(["git", *args])


def fetch(path):
    request = urllib.request.Request(
        SITE + path, headers={"Cache-Control": "no-cache", "User-Agent": "con-docs-ci"}
    )
    with urllib.request.urlopen(request, timeout=15) as response:
        if response.url != request.full_url:
            raise ValueError(f"redirected {path}")
        return response.read(8 * 1024 * 1024)


def verify(expected, get=fetch):
    marker = get("/docs-revision.json")
    data = json.loads(marker)
    sha = data["revision"]
    if data["repository"] != REPO or not re.fullmatch("[0-9a-f]{40}", sha or ""):
        raise ValueError("unidentified docs build")
    # Queued deploys can legitimately publish a newer main before this check.
    if sha != expected:
        git("merge-base", "--is-ancestor", expected, sha)
        git("merge-base", "--is-ancestor", sha, "origin/main")
    manifest = json.loads(git("show", f"{sha}:docs/manifest.json"))
    items = manifest["extra"] + [i for g in manifest["groups"] for i in g["items"]]
    paths = {}
    for item in items:
        if "hash" in item:
            continue
        path = item["path"]
        route = item.get("route") or "/" + path.removesuffix(".md")
        paths[route.rstrip("/") + ".md"] = path
    mirrors = data["mirrors"]
    if paths.keys() != mirrors.keys() or "/changelog.md" not in paths:
        raise ValueError("incomplete route set")

    def check(url):
        row = mirrors[url]
        path = paths[url]
        source = git("show", f"{sha}:{path}")
        if row["path"] != path or hashlib.sha256(source).hexdigest() != row["source"]:
            raise ValueError(f"source mismatch {path}")
        if hashlib.sha256(get(url)).hexdigest() != row["mirror"]:
            raise ValueError(f"published bytes mismatch {url}")

    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        list(pool.map(check, paths))
    if marker != get("/docs-revision.json"):
        raise ValueError("deployment changed during verification")
    return sha


if __name__ == "__main__":
    expected = git("rev-parse", "HEAD").decode().strip()
    for attempt in range(20):
        try:
            git("fetch", "--quiet", "origin", "main:refs/remotes/origin/main")
            live = verify(expected)
            print(f"Verified all public mirrors at {live}")
            break
        except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as error:
            if attempt == 19:
                raise
            print(f"Waiting for {expected}: {error}", flush=True)
            time.sleep(15)
