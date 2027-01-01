"""Keep macOS sealed resource paths stable across Finder copies."""

import argparse
import os
import unicodedata
from pathlib import Path


def resource_names(app: Path, check: bool) -> None:
    root = app / "Contents" / "Resources"
    if not root.is_dir():
        raise SystemExit(f"Missing resource directory: {root}")
    # Only rename resource entries, never follow links into nested code.
    for directory, folders, files in os.walk(root, topdown=False):
        for name in folders + files:
            normalized = unicodedata.normalize("NFD", name)
            if normalized == name:
                continue
            source = Path(directory) / name
            target = source.with_name(normalized)
            if check:
                raise SystemExit(f"Finder may rename sealed resource: {source}")
            # APFS resolves equivalent spellings to the same entry. Never
            # replace another entry on a normalization-sensitive volume.
            if os.path.lexists(target) and not os.path.samestat(source.lstat(), target.lstat()):
                raise SystemExit(f"Resource name collision: {source} and {target}")
            source.rename(target)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("app", type=Path)
    args = parser.parse_args()
    resource_names(args.app, args.check)
