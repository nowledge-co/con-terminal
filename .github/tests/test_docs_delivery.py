import hashlib
import json
import runpy
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

verify = runpy.run_path(str(Path(__file__).resolve().parents[2] / 'scripts/docs/verify_live.py'))['verify']
SHA = '1' * 40
DIGEST = hashlib.sha256(b'published').hexdigest()


class Delivery(unittest.TestCase):
    def setUp(self):
        self.marker = {
            'repository': 'nowledge-co/con-terminal', 'revision': SHA,
            'mirrors': {'/changelog.md': {
                'path': 'CHANGELOG.md', 'source': DIGEST, 'mirror': DIGEST,
            }},
        }
        self.files = {'/changelog.md': b'published'}
        self.reads = 0

    def get(self, url):
        if url == '/docs-revision.json':
            self.reads += 1
            return json.dumps(self.marker).encode()
        return self.files[url]

    def git(self, command, *args):
        if command == 'merge-base':
            raise subprocess.CalledProcessError(1, command)
        if args[0].endswith('manifest.json'):
            return b'{"extra":[{"path":"CHANGELOG.md","route":"/changelog/"}],"groups":[]}'
        return b'published'

    def check(self):
        with patch.dict(verify.__globals__, git=self.git):
            return verify(SHA, self.get)

    def test_complete(self):
        self.assertEqual(self.check(), SHA)
        self.assertEqual(self.reads, 2)

    def test_unknown_revision(self):
        self.marker['revision'] = None
        with self.assertRaises(ValueError):
            self.check()

    def test_old_build(self):
        self.marker['revision'] = '2' * 40
        with self.assertRaises(subprocess.CalledProcessError):
            self.check()

    def test_missing_route(self):
        self.marker['mirrors'].clear()
        with self.assertRaisesRegex(ValueError, 'route'):
            self.check()

    def test_wrong_source(self):
        self.marker['mirrors']['/changelog.md']['source'] = '0' * 64
        with self.assertRaisesRegex(ValueError, 'source'):
            self.check()

    def test_stale_cdn(self):
        self.files['/changelog.md'] = b'old'
        with self.assertRaisesRegex(ValueError, 'published bytes'):
            self.check()

    def test_concurrent_deploy(self):
        original = self.get
        self.get = lambda url: original(url) if self.reads < 1 or url != '/docs-revision.json' else b'{}'
        with self.assertRaisesRegex(ValueError, 'changed'):
            self.check()
