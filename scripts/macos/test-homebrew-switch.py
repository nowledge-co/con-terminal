#!/usr/bin/env python3
"""Exercise the two generated macOS casks with local DMGs and an isolated brew."""

import argparse
import hashlib
import os
from pathlib import Path
import re
import runpy
import select
import shutil
import subprocess as sp
import tempfile

HERE = Path(__file__).resolve().parent
verify = runpy.run_path(str(HERE / "test-signed-roundtrip.py"))["verify"]


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def exercise(root, beta, candidate, upgrade):
    source = Path(sp.check_output(["brew", "--repository"], text=True).strip())
    prefix = root / "brew"
    apps = root / "Applications"
    apps.mkdir()
    home = root / "home"
    home.mkdir()
    (root / "tmp").mkdir()
    env = dict(
        HOME=str(home),
        CFFIXED_USER_HOME=str(home),
        TMPDIR=str(root / "tmp"),
        HOMEBREW_TEMP=str(root / "tmp"),
        PATH=f"{prefix}/bin:/usr/bin:/bin:/usr/sbin:/sbin",
        HOMEBREW_NO_AUTO_UPDATE="1",
        HOMEBREW_NO_ANALYTICS="1",
        HOMEBREW_NO_INSTALL_FROM_API="1",
        HOMEBREW_NO_INSTALL_CLEANUP="1",
        HOMEBREW_NO_INSTALLED_DEPENDENTS_CHECK="1",
        HOMEBREW_NO_AUTOREMOVE="1",
        GIT_ALLOW_PROTOCOL="file",
        HOMEBREW_CACHE=str(root / "cache"),
        HOMEBREW_LOGS=str(root / "logs"),
        HOMEBREW_CASK_OPTS=f"--appdir={apps}",
        HOMEBREW_NO_ENV_HINTS="1",
    )

    def run(*args, **kwargs):
        return sp.run(
            args, cwd=root, env=env, text=True, check=True, timeout=120, **kwargs
        )

    run("git", "clone", "-q", "--no-hardlinks", "--depth", "1", source.as_uri(), prefix)
    runtime = Path("Library/Homebrew/vendor/portable-ruby")
    ruby = (source / runtime / "current").resolve(strict=True)
    shutil.copytree(ruby, prefix / runtime / ruby.name, symlinks=True)
    (prefix / runtime / "current").symlink_to(ruby.name)
    brew = prefix / "bin/brew"
    for flag, expected in [("--prefix", prefix), ("--caskroom", prefix / "Caskroom")]:
        result = run(brew, flag, stdout=sp.PIPE).stdout.strip()
        check(Path(result).resolve() == expected, f"unexpected {flag}: {result}")

    tap = prefix / "Library/Taps/nowledge-co/homebrew-tap"
    casks = tap / "Casks"
    casks.mkdir(parents=True)
    run("git", "init", "-q", tap)
    # brew upgrade may consult core after replacing a cask. Keep that lookup local.
    run("git", "init", "-q", prefix / "Library/Taps/homebrew/homebrew-core")
    run(brew, "ruby", HERE / "test-homebrew-cask.rb", casks)
    templates = {p.stem: p.read_text() for p in casks.glob("*.rb")}

    def prepare(token, image):
        sp.run(["xcrun", "stapler", "validate", image], check=True, timeout=60)
        path = casks / f"{token}.rb"
        text = templates[token]
        pattern = (
            r"con-Beta-(\d+\.\d+\.\d+-beta\.\d+)"
            if token == "con-beta"
            else r"con-(\d+\.\d+\.\d+)"
        )
        match = re.fullmatch(pattern + r"-macos-arm64\.dmg", image.name)
        check(match, f"expected an arm64 release filename: {image.name}")
        text = re.sub(r'  version "[^"]+"', f'  version "{match[1]}"', text)
        digest = hashlib.sha256(image.read_bytes()).hexdigest()
        text = re.sub(r'    sha256 "[^"]+"', f'    sha256 "{digest}"', text, count=1)
        text = re.sub(r'    url "[^"]+"', f'    url "{image.as_uri()}"', text, count=1)
        path.write_text(text)
        return "con-cli " + match[1]

    # Run the production ownership check against the real Caskroom layout.
    installer = (HERE.parent / "install.sh").read_text()
    guard = installer[
        installer.index("check_cask_owner() {") : installer.index("base_url=")
    ]
    cli = prefix / "bin/con-cli"
    marker = home / ".config/con/con.conf"
    marker.parent.mkdir(parents=True)
    marker.write_text("con.version = 1\n")
    with sp.Popen(
        ["/bin/zsh", "-f"], cwd=root, env=env, stdin=sp.PIPE, stdout=sp.PIPE, text=True
    ) as shell:
        try:
            sequence = [
                ("con-beta", beta),
                ("con-beta" if upgrade else "con", candidate),
                ("con-beta", beta),
            ]
            for index, (token, image) in enumerate(sequence):
                expected = prepare(token, image)
                ref = f"nowledge-co/tap/{token}"
                app = apps / ("con Beta.app" if token == "con-beta" else "con.app")
                if upgrade and index == 1:
                    run(brew, "upgrade", "--cask", "--greedy", ref)
                else:
                    run(brew, "install", "--cask", f"--appdir={apps}", ref)
                build = verify(app, "beta" if token == "con-beta" else "stable")
                check(
                    cli.is_symlink() and cli.samefile(app / "Contents/MacOS/con-cli"),
                    "wrong Homebrew link",
                )
                check(build.label == expected, "installed wrong build")
                probe = sp.run(
                    [
                        "/bin/sh",
                        "-eu",
                        "-c",
                        'fail() { echo "$*"; exit 1; }\n' + guard + "check_cask_owner",
                    ],
                    env=dict(
                        env,
                        HOMEBREW_PREFIX=str(prefix),
                        target=str(app),
                        app_name=app.name,
                        channel="Beta" if token == "con-beta" else "",
                    ),
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                check(
                    probe.returncode == 1
                    and f"nowledge-co/tap/{token}" in probe.stdout,
                    "direct installer failed to recognize the installed cask",
                )
                check(
                    run(
                        "/bin/zsh", "-fc", "con-cli --version", stdout=sp.PIPE
                    ).stdout.strip()
                    == expected,
                    "fresh shell resolved wrong CLI",
                )
                shell.stdin.write("con-cli --version || echo failed\n")
                shell.stdin.flush()
                check(
                    select.select([shell.stdout], [], [], 15)[0], "old shell timed out"
                )
                check(
                    shell.stdout.readline().strip() == expected,
                    "old shell resolved wrong CLI",
                )
                print(f"{token}: {expected} in existing and fresh shells", flush=True)
                if upgrade and index == 0:
                    continue
                run(brew, "uninstall", "--cask", ref)
                check(not os.path.lexists(cli) and not app.exists(), "stale app or CLI")
                check(marker.read_text() == "con.version = 1\n", "config changed")
        finally:
            shell.stdin.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("beta", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument(
        "--upgrade-beta",
        action="store_true",
        help="upgrade in place to a newer Beta instead of switching to Stable",
    )
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="con-brew-", dir="/tmp") as directory:
        exercise(
            Path(directory).resolve(),
            args.beta.resolve(),
            args.candidate.resolve(),
            args.upgrade_beta,
        )
