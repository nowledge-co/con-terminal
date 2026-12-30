"""Emit the metadata consumed by the Android installer."""
import argparse
import hashlib
import json
import os
import pathlib
import re
import subprocess


# Public certificate shared by production builds 250 and 251. A rotation
# requires a reviewed migration for clients checking the installed signer.
SIGNER = "4e5ddb0495fea41edb66cfb02d55bd61e4f2eeb053ee3f8745196f30554d00a8"


def verify_identity(apk, version, code):
    tools = pathlib.Path(os.environ["ANDROID_HOME"]) / "build-tools" / "35.0.0"
    report = subprocess.check_output(
        [tools / "apksigner", "verify", "--print-certs", apk], text=True
    )
    signers = re.findall(r"^Signer #\d+ certificate SHA-256 digest: (\S+)$", report, re.M)
    if signers != [SIGNER]:
        raise ValueError("APK signer differs from installed production builds")
    badging = subprocess.check_output([tools / "aapt2", "dump", "badging", apk], text=True)
    package = re.match(r"package: name='([^']+)' versionCode='([^']+)' versionName='([^']+)'", badging)
    if not package or package.groups() != ("co.nowledge.terminal.mobile", str(code), version):
        raise ValueError("APK package or version does not match the Android reservation")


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
    feed = manifest(args.apk, args.version, args.code, args.notes)
    verify_identity(args.apk, args.version, args.code)
    print(feed)
