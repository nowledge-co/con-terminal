"""Emit the metadata consumed by the Android installer."""
import argparse
import hashlib
import json
import pathlib
import re


def manifest(apk, version, code, notes):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version) or not 0 < code <= 2_100_000_000:
        raise ValueError("Invalid Android version")
    size = apk.stat().st_size
    if not 0 < size <= 64 * 1024 * 1024:
        raise ValueError("Invalid APK size")
    with apk.open("rb") as source:
        digest = hashlib.file_digest(source, "sha256").hexdigest()
    result = dict(versionCode=code, versionName=version, size=size, sha256=digest, notes=notes)
    encoded = json.dumps(result, ensure_ascii=False)
    if len(encoded.encode()) > 65535:
        raise ValueError("Release notes exceed feed limit")
    return encoded


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("apk", type=pathlib.Path)
    parser.add_argument("version")
    parser.add_argument("code", type=int)
    parser.add_argument("notes")
    args = parser.parse_args()
    print(manifest(args.apk, args.version, args.code, args.notes))
