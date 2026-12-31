"""Exercise the Stable gate without a live release, tokens or package pushes."""
from pathlib import Path
import tempfile
import unittest
import runpy

from test_workflow_policy import workflow, triggered, ROOT

SCRIPT = ROOT / ".github/scripts/check_stable_flatpak.py"
TAG = "v1.0.0"
REPO = "nowledge-co/con-terminal"


class StableFlatpak(unittest.TestCase):
    def test_stable_dispatch_only_after_finalization(self):
        self.assertFalse(triggered("publish-flatpak.yml", [], ref=TAG, tag=True))
        job = workflow("release-finalize.yml")["jobs"]["dispatch-stable-flatpak"]
        self.assertEqual(job["needs"], "finalize")
        self.assertIn("outputs.ready == 'true'", job["if"])
        self.assertIn("!contains(needs.finalize.outputs.tag, '-')", job["if"])
        self.assertIn('--ref "$TAG"', job["steps"][0]["run"])
        jobs = workflow("publish-flatpak.yml")["jobs"]
        self.assertEqual(jobs["build-flatpak"]["needs"], "release-channel")
        self.assertIn("outputs.published != 'true'", jobs["build-flatpak"]["if"])
        self.assertIn(SCRIPT.name, jobs["release-channel"]["steps"][-1]["run"])

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.pages = Path(tmp.name)
        (self.pages / "appcast").mkdir()
        self.release = dict(tagName=TAG, isDraft=False, isPrerelease=False)
        self.validate = runpy.run_path(str(SCRIPT))["validate"]
        for target, ext in [("macos-arm64", "dmg"), ("macos-x86_64", "dmg"),
                            ("linux-arm64", "tar.gz"), ("linux-x86_64", "tar.gz"),
                            ("windows-x86_64", "zip")]:
            url = f"https://github.com/{REPO}/releases/download/{TAG}/con-1.0.0-{target}.{ext}"
            (self.pages / "appcast" / f"stable-{target}.xml").write_text(
                '<rss xmlns:s="http://www.andymatuschak.org/xml-namespaces/sparkle">'
                '<channel><item><s:shortVersionString>1.0.0</s:shortVersionString>'
                f'<enclosure url="{url}"/></item></channel></rss>')

    def test_public_release_and_every_target_must_agree(self):
        self.validate(self.pages, REPO, TAG, self.release)
        for change in [dict(isDraft=True), dict(isPrerelease=True), dict(tagName="v1.0.1")]:
            with self.assertRaises(ValueError):
                self.validate(self.pages, REPO, TAG, self.release | change)
        for feed in (self.pages / "appcast").glob("*.xml"):
            original = feed.read_text()
            for bad in [original.replace("1.0.0", "1.0.1"), original.replace(REPO, "other/repo")]:
                feed.write_text(bad)
                with self.assertRaises(ValueError):
                    self.validate(self.pages, REPO, TAG, self.release)
            feed.write_text(original)
