"""Emit a reproducible review inventory, never local Cargo paths or credentials."""

import argparse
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


# Use one reviewed source per shared text. A version change must not
# silently substitute a different license or drop an attribution.
SOURCES = {
    "MPL-2.0": ("option-ext", "LICENSE.txt"),
    "Unicode-3.0": ("icu_collections", "LICENSE"),
    "CDLA-Permissive-2.0": ("webpki-roots", "LICENSE"),
    "bzip2-1.0.6": ("libbz2-rs-sys", "LICENSE"),
}


INDIVIDUAL = {"BSD-2-Clause", "BSD-3-Clause", "0BSD", "ISC", "Zlib"}


UPSTREAM = Path(__file__).resolve().parents[2] / "assets/notices/upstream"


def upstream_notice(pkg, root, index):
    key = f"{pkg['name']} {pkg['version']}"
    if key not in index:
        return None
    url, digest, *status = index[key]
    if status not in ([], ["partial"]):
        raise ValueError(f"Review upstream status for {key}")
    vcs = json.loads((root / ".cargo_vcs_info.json").read_text(encoding="utf-8"))
    revision = vcs["git"]["sha1"]
    # Monorepo manifests often point into a mutable /tree/main/crates/…
    # path. Only the archive's source revision identifies the release.
    repo = urlsplit(pkg["repository"])
    parts = repo.path.strip("/").split("/")
    if (repo.scheme != "https" or repo.netloc != "github.com"
            or len(parts) < 2 or (len(parts) > 2 and parts[2] != "tree")):
        raise ValueError(f"Review upstream repository for {key}")
    prefix = f"https://raw.githubusercontent.com/{parts[0]}/{parts[1].removesuffix('.git')}/{revision}/"
    if (not url.startswith(prefix) or "/" in url[len(prefix):]
            or not url[len(prefix):].startswith(("LICENSE", "COPYING"))
            or len(revision) != 40
            or any(c not in "0123456789abcdef" for c in revision)
            or len(digest) != 64 or any(c not in "0123456789abcdef" for c in digest)):
        raise ValueError(f"Review upstream source for {key}")
    data = (UPSTREAM / f"{digest}.txt").read_bytes().replace(b"\r\n", b"\n")
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Review upstream notice for {key}")
    return url, data.decode("utf-8").strip(), bool(status)


def efi_terms(authors):
    """Keep the r-efi license and copyright block, excluding contributor contacts."""
    notice, marker, _ = authors.partition("\nAUTHORS: (ordered alphabetically)")
    if (not marker or "AUTHORS-MIT:" not in notice
            or "Permission is hereby granted" not in notice
            or "Copyright (C)" not in notice):
        raise ValueError("Review r-efi AUTHORS format")
    return notice.rstrip()


def rust_notices(metadata, upstream=None):
    groups = {key: [] for key in SOURCES}
    files = []
    remaining = []
    for pkg in metadata["packages"]:
        if not pkg["source"]:
            continue
        if pkg["license"] in groups:
            groups[pkg["license"]].append(pkg)
        if pkg["license_file"] or pkg["license"] in INDIVIDUAL:
            files.append(pkg)
        elif pkg["license"] not in groups:
            remaining.append(pkg)

    def link(pkg):
        if pkg["source"].startswith("git+https://github.com/wey-gu/zed?rev="):
            revision = urlsplit(pkg["source"]).fragment
            if len(revision) != 40 or any(c not in "0123456789abcdef" for c in revision):
                raise ValueError("Review GPUI revision")
            return f"{pkg['name']} {pkg['version']}  https://github.com/wey-gu/zed/tree/{revision}"
        if pkg["source"] != "registry+https://github.com/rust-lang/crates.io-index":
            raise ValueError(f"Review source for {pkg['name']}")
        name, version = pkg["name"], pkg["version"]
        return f"{name} {version}  https://crates.io/crates/{name}/{version}"

    def terms(pkg, filename):
        root = Path(pkg["manifest_path"]).parent.resolve()
        path = (root / filename).resolve()
        path.relative_to(root)
        text = "\n".join(line.rstrip() for line in path.read_text(encoding="utf-8").splitlines()).strip()
        if not text:
            raise ValueError(f"Empty license for {pkg['name']}")
        return text

    sections = []
    for license_id, packages in groups.items():
        name, filename = SOURCES[license_id]
        # MPL sources use different filenames and URL spellings. For the
        # remaining groups verify every package still has identical terms.
        texts = {terms(pkg, filename) for pkg in packages
                 if license_id != "MPL-2.0" or pkg["name"] == name}
        if len(texts) != 1:
            raise ValueError(f"Review shared license source for {license_id}")
        links = sorted(map(link, packages))
        sections.append("\n".join([license_id, *links, "", texts.pop()]))
    attributions = {}
    for pkg in sorted(files, key=link):
        filename = pkg["license_file"]
        if not filename:
            root = Path(pkg["manifest_path"]).parent
            candidates = [p for p in root.iterdir() if p.is_file()
                          and p.name.lower().startswith(("license", "licence", "copying"))]
            if len(candidates) != 1:
                raise ValueError(f"Review license files for {pkg['name']}")
            filename = candidates[0].name
        key = (pkg["license"] or "License file", terms(pkg, filename))
        attributions.setdefault(key, []).append(link(pkg))
    for (label, text), links in attributions.items():
        sections.append("\n".join([label, *links, "", text]))
    # Include every published root notice, including alternative licenses
    # and additional copyright files. Share only matching normalized texts.
    prefixes = ("license", "licence", "copying", "notice", "copyright", "unlicense")
    texts = {}
    unresolved = []
    used = set()
    for pkg in sorted(remaining, key=link):
        root = Path(pkg["manifest_path"]).parent
        paths = sorted(p for p in root.iterdir()
                       if p.name.lower().startswith(prefixes) and p.is_file())
        entry = f"{link(pkg)}  [{pkg['license']}]"
        if pkg["name"] == "r-efi":
            text = efi_terms(terms(pkg, "AUTHORS"))
            texts.setdefault(text, []).append(f"{entry}  AUTHORS")
        elif not paths:
            extra = upstream_notice(pkg, root, upstream or {})
            if extra:
                url, text, partial = extra
                used.add(f"{pkg['name']} {pkg['version']}")
                texts.setdefault(text, []).append(f"{entry}  {url}")
                # These upstream files explain the licensing choices but do
                # not include the full terms. Keep the review flag visible.
                if partial:
                    unresolved.append(entry)
            else:
                unresolved.append(entry)
        if pkg["name"] == "mathjax-svg-rs":
            paths.append(root / "js/dist/NOTICE.txt")
        for path in paths:
            relative = path.relative_to(root).as_posix()
            texts.setdefault(terms(pkg, relative), []).append(f"{entry}  {relative}")
    if used != set(upstream or {}):
        raise ValueError(f"Review obsolete notices: {sorted(set(upstream) - used)}")
    for text, entries in texts.items():
        sections.append("\n".join([*entries, "", text]))
    if unresolved:
        sections.append("\n".join([
            "Packages needing additional review without a root notice file",
            "See the linked package sources for additional terms and attribution.",
            *unresolved,
        ]))
    return "\n\n".join(sections) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check-notices", action="store_true")
    mode.add_argument("--print-notices", action="store_true")
    args = parser.parse_args()
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"]
    ))
    rows = inventory(metadata)
    if args.check_notices or args.print_notices:
        index = json.loads((UPSTREAM / "index.json").read_text(encoding="utf-8"))
        notices = rust_notices(metadata, index)
    if args.check_notices:
        path = Path(__file__).resolve().parents[2] / "assets/notices/Rust.txt"
        if path.read_text(encoding="utf-8") != notices:
            parser.error("Rust notices changed. Review --print-notices against assets/notices/Rust.txt")
    elif args.print_notices:
        print(notices, end="")
    else:
        print(json.dumps(rows, indent=2))
