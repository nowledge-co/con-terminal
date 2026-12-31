"""Run Sparkle against a disposable, locally signed patch with no public feeds."""

import base64
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import plistlib
import shutil
import subprocess as sp
import tempfile
import threading
import time
import uuid

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

HERE = Path(__file__).resolve().parent
FRAMEWORK = HERE.parents[1] / ".sparkle/Sparkle.framework"


def run(*args, **kwargs):
    sp.run(args, check=True, timeout=60, **kwargs)


def exercise(root, server, bundle, fail_launch):
    public = root / "public"
    public.mkdir()
    url = f"http://127.0.0.1:{server.server_port}"
    key = Ed25519PrivateKey.generate()
    app = root / "Patch.app"
    contents = app / "Contents"
    binary = contents / "MacOS/probe"
    binary.parent.mkdir(parents=True)
    run("ditto", FRAMEWORK, contents / "Frameworks/Sparkle.framework")
    run(
        "xcrun",
        "clang",
        "-fobjc-arc",
        "-framework",
        "AppKit",
        "-F",
        FRAMEWORK.parent,
        "-framework",
        "Sparkle",
        "-Wl,-rpath,@executable_path/../Frameworks",
        HERE / "test-sparkle-patch.m",
        "-o",
        binary,
    )

    def build(number, version):
        info = dict(
            CFBundleIdentifier=bundle,
            CFBundleExecutable="probe",
            CFBundleName="Patch",
            CFBundleVersion=str(number),
            CFBundleShortVersionString=version,
            CFBundlePackageType="APPL",
            LSUIElement=True,
            FailLaunch=fail_launch and number == 2,
            SUFeedURL=url + "/stable.xml",
            SUEnableAutomaticChecks=False,
            SUAllowsAutomaticUpdates=False,
            SUAutomaticallyUpdate=False,
            SUPublicEDKey=base64.b64encode(
                key.public_key().public_bytes_raw()
            ).decode(),
        )
        (contents / "Info.plist").write_bytes(plistlib.dumps(info))
        run("codesign", "--force", "--sign", "-", app)

    build(2, "1.0.1")
    archive = public / "Patch.dmg"
    run(
        "hdiutil",
        "create",
        "-quiet",
        "-volname",
        bundle,
        "-srcfolder",
        app,
        "-format",
        "UDZO",
        archive,
    )
    build(1, "1.0.0")
    feed = public / "stable.xml"
    started = root / "started"
    env = dict(
        HOME=str(root),
        CFFIXED_USER_HOME=str(root),
        PATH="/usr/bin:/bin",
        TMPDIR=str(root) + "/",
    )
    backup = root / "previous" / "Patch.app"
    backup.parent.mkdir()
    run("ditto", app, backup)
    modes = (
        [("install", 0)]
        if fail_launch
        else [("decline", 10), ("invalid", 11), ("install", 0)]
    )
    for mode, expected in modes:
        server.requests.clear()
        signer = Ed25519PrivateKey.generate() if mode == "invalid" else key
        feed.unlink(missing_ok=True)
        run(
            "bash",
            HERE.parent / "sparkle/update-appcast.sh",
            env=dict(
                os.environ,
                APPCAST_FILE=str(feed),
                APPCAST_TITLE="Patch",
                APPCAST_LINK=url,
                ITEM_TITLE="Patch 1.0.1",
                ITEM_VERSION="2",
                ITEM_SHORT_VERSION="1.0.1",
                ITEM_URL=url + "/Patch.dmg",
                ITEM_LENGTH=str(archive.stat().st_size),
                ITEM_SIGNATURE=base64.b64encode(
                    signer.sign(archive.read_bytes())
                ).decode(),
            ),
        )
        started.unlink(missing_ok=True)
        result = sp.run(
            [binary, "-Decline", "YES" if mode == "decline" else "NO"],
            cwd=root,
            env=env,
            timeout=60,
        )
        if result.returncode != expected:
            raise RuntimeError(f"{mode}: exit {result.returncode}")
        if mode == "install":
            for _ in range(150):
                if started.exists() and started.read_text() == (
                    "failed" if fail_launch else "1.0.1"
                ):
                    break
                time.sleep(0.2)
            else:
                raise RuntimeError("updated app did not relaunch")
        # Let the rejected installer finish its XPC teardown before retrying.
        if mode == "invalid":
            time.sleep(3)
        if ("/Patch.dmg" in server.requests) != (mode != "decline"):
            raise RuntimeError(f"unexpected requests for {mode}: {server.requests}")
        run("codesign", "--verify", "--strict", app)
        version = plistlib.loads((contents / "Info.plist").read_bytes())[
            "CFBundleShortVersionString"
        ]
        if version != ("1.0.1" if mode == "install" else "1.0.0"):
            raise RuntimeError(f"unexpected installed version {version}")
        print(mode, version, flush=True)
    if fail_launch:
        # Explicit operator recovery of a disposable fixture, not Sparkle rollback.
        run("codesign", "--verify", "--strict", backup)
        app.rename(root / "failed.app")
        backup.rename(app)
        started.unlink()
        run(binary, "-CheckRestored", "YES", env=env, cwd=root)
        if started.read_text() != "1.0.0":
            raise RuntimeError("prior bundle did not start")
        print("restored 1.0.0 after simulated 1.0.1 startup failure", flush=True)


class Handler(SimpleHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        super().do_GET()


def rehearsal(fail_launch):
    bundle = "co.nowledge.con.patch-test." + uuid.uuid4().hex
    with tempfile.TemporaryDirectory(prefix="con-patch-") as tmp:
        root = Path(tmp).resolve()

        def serve(*args):
            return Handler(*args, directory=str(root / "public"))

        with ThreadingHTTPServer(("127.0.0.1", 0), serve) as server:
            server.requests = []
            threading.Thread(target=server.serve_forever, daemon=True).start()
            try:
                exercise(root, server, bundle, fail_launch)
            finally:
                server.shutdown()
                # LaunchServices may relaunch outside the original HOME.
                sp.run(["defaults", "delete", bundle], stderr=sp.DEVNULL)
                cache = Path.home() / "Library/Caches" / bundle
                if cache.is_dir():
                    shutil.rmtree(cache)


if __name__ == "__main__":
    rehearsal(False)
    rehearsal(True)
