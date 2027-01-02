import concurrent.futures
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / ".github/scripts/companion_build.py"


def git(repo, *args):
    return subprocess.check_output(
        ["git", "-C", repo, *args], text=True, stderr=subprocess.PIPE
    ).strip()


class CompanionBuild(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        git(self.base, "init", "--bare", "origin")
        self.repos = [self.base / "a", self.base / "b"]
        git(self.base, "clone", "origin", "a")
        a = self.repos[0]
        git(a, "config", "user.email", "test@example.org")
        git(a, "config", "user.name", "Test")
        git(a, "commit", "--allow-empty", "-m", "fixture")
        git(a, "push", "origin", "HEAD")
        git(self.base, "clone", "origin", "b")
        self.sha = git(a, "rev-parse", "HEAD")

    def run_script(self, repo, key, sha=None):
        out = repo / "outputs"
        out.write_text("")
        subprocess.run(
            ["python3", SCRIPT],
            cwd=repo,
            check=True,
            capture_output=True,
            env=dict(
                os.environ,
                SOURCE_SHA=sha or self.sha,
                RELEASE_KEY=key,
                GITHUB_OUTPUT=str(out),
            ),
        )
        return int(out.read_text().removeprefix("build="))

    def test_concurrent_releases_and_retry(self):
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            builds = list(
                pool.map(self.run_script, self.repos, ["manual-7", "v1.0.0-beta.1"])
            )
        self.assertEqual(sorted(builds), [252, 253])
        self.assertEqual(self.run_script(self.repos[1], "manual-7"), builds[0])
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_script(self.repos[0], "manual-7", "0" * 40)

    def test_same_release_reserves_once_above_standalone_android(self):
        git(self.repos[0], "push", "origin", "HEAD:refs/tags/android-build-360")
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            self.assertEqual(
                list(pool.map(self.run_script, self.repos, ["manual-9"] * 2)),
                [361, 361],
            )

    def test_actual_finalizer_step(self):
        workflow = yaml.load(
            (ROOT / ".github/workflows/release-finalize.yml").read_text(),
            Loader=yaml.BaseLoader,
        )
        step = next(
            s for s in workflow["jobs"]["finalize"]["steps"] if s.get("id") == "mobile"
        )
        a = self.repos[0]
        (a / ".github").symlink_to(ROOT / ".github")
        fixture = a / "mobile/scripts/distribute-testflight.rb"
        fixture.parent.mkdir(parents=True)
        fixture.touch()
        git(a, "add", "mobile")
        git(a, "commit", "-m", "mobile")
        sha = git(a, "rev-parse", "HEAD")
        git(a, "push", "origin", "HEAD")
        git(a, "tag", "desktop-only-v0.1.0-beta.252")
        for tag, expected in [
            ("v0.1.0-beta.251", ["version=0.1.0", "build=251"]),
            ("v0.1.0-beta.252", ["version=0.1.0"]),
            ("v0.1.0-dev.9", []),
            ("v1.0.0", ["version=1.0.0", "build=252"]),
            ("v1.0.0", ["version=1.0.0", "build=252"]),
            ("v1.0.0-rc.1", []),
            ("v0.1.0-beta.253", ["version=0.1.0", "build=253"]),
        ]:
            out = a / "outputs"
            out.write_text("")
            subprocess.run(
                ["bash", "-eo", "pipefail", "-c", step["run"]],
                cwd=a,
                check=True,
                env=dict(os.environ, TAG=tag, SHA=sha, GITHUB_OUTPUT=str(out)),
            )
            self.assertEqual(out.read_text().splitlines(), expected, tag)

    def test_stable_compares_deliveries_not_reservations(self):
        a = self.repos[0]
        git(a, "tag", "companions-delivered-9")
        for path, expected in [
            ("mobile/README.md", False), ("crates/con-remote/web/index.js", False),
            ("mobile/ios/app.swift", True), ("mobile/android/app.gradle", True),
            ("assets/icons/agents/icon.svg", True), ("crates/con-remote/web/icon.png", True),
        ]:
            file = a / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.touch()
            git(a, "add", path)
            git(a, "commit", "-m", path)
            sha = git(a, "rev-parse", "HEAD")
            out = a / "outputs"
            out.write_text("")
            key = f"v1.0.{len(git(a, 'log', '--oneline').splitlines())}"
            subprocess.run(["python3", SCRIPT], cwd=a, check=True,
                           env=dict(os.environ, SOURCE_SHA=sha, RELEASE_KEY=key, GITHUB_OUTPUT=str(out)))
            self.assertEqual(bool(out.read_text()), expected, path)
            if expected:
                number = out.read_text().strip().split("=")[1]
                self.assertEqual(self.run_script(a, key, sha), int(number))
                git(a, "tag", "companions-delivered-" + number)
