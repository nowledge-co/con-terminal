"""Emit a reproducible review inventory, never local Cargo paths or credentials."""

import hashlib
import json
import subprocess
from pathlib import Path
from urllib.parse import urlsplit


def inventory(metadata):
    rows = []
    for package in metadata["packages"]:
        source = package["source"]
        if source is None:
            if package["id"] not in metadata["workspace_members"]:
                raise ValueError(f"external path dependency: {package['name']}")
            continue
        kind, url = source.split("+", 1)
        origin = urlsplit(url)
        revision = origin.fragment
        if kind == "git" and (
            len(revision) != 40 or any(c not in "0123456789abcdef" for c in revision)
        ):
            raise ValueError(f"missing Git revision: {package['name']}")
        row = {
            "name": package["name"],
            "version": package["version"],
            "license": package["license"],
            "source": f"{kind}:{origin.hostname}{origin.path}",
        }
        if kind == "git":
            row["revision"] = revision
        if package["license_file"]:
            root = Path(package["manifest_path"]).parent.resolve()
            path = (root / package["license_file"]).resolve()
            row["license_file"] = path.relative_to(root).as_posix()
            row["license_sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
        elif not row["license"]:
            raise ValueError(f"missing license: {package['name']}")
        rows.append(row)
    return sorted(
        rows,
        key=lambda r: (r["name"], r["version"], r["source"], r.get("revision", "")),
    )


if __name__ == "__main__":
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"]
    )
    print(json.dumps(inventory(json.loads(metadata)), indent=2))
