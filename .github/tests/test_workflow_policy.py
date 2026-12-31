"""Exercise actual workflow filters, without building Rust or contacting GitHub.

The matcher covers the literal/*/** and numeric tag subset used by these workflow filters;
GitHub remains the event dispatcher. actionlint separately checks YAML/schema.
"""
import os
import subprocess
import tempfile
import re
import unittest
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
HEAVY = ('ci-portable.yml', 'e2e.yml', 'ci-macos-ghostty.yml',
         'ci-macos-packaging.yml', 'publish-flatpak.yml')


def workflow(name):
    # BaseLoader preserves the literal "on" key instead of YAML 1.1's bool.
    return yaml.load((ROOT / '.github/workflows' / name).read_text(), Loader=yaml.BaseLoader)


def matches(path, pattern):
    digits = '[0-9]+'
    if any(c in pattern.replace(digits, '') for c in '?[]+!'):
        raise AssertionError(f'Extend the test matcher for new pattern syntax: {pattern}')
    expression = ''
    index = 0
    while index < len(pattern):
        if pattern.startswith(digits, index):
            expression += digits
            index += len(digits)
        elif pattern[index:index + 3] == '**/':
            expression += '(?:.*/)?'
            index += 3
        elif pattern[index:index + 2] == '**':
            expression += '.*'
            index += 2
        elif pattern[index] == '*':
            expression += '[^/]*'
            index += 1
        else:
            expression += re.escape(pattern[index])
            index += 1
    return re.fullmatch(expression, path) is not None


def triggered(name, files, event='push', ref='main', tag=False):
    events = workflow(name)['on']
    if event not in events:
        return False
    if event not in ('push', 'pull_request'):
        return True
    config = events[event] or {}
    if event == 'push':
        wanted, other = ('tags', 'branches') if tag else ('branches', 'tags')
        if wanted in config and not any(matches(ref, p) for p in config[wanted]):
            return False
        if wanted not in config and other in config:
            return False
        if tag:
            return True  # GitHub does not evaluate path filters on tag pushes.
    patterns = config.get('paths')
    if patterns is None:
        return True
    for file in files:
        included = False
        for pattern in patterns:
            negative = pattern.startswith('!')
            if matches(file, pattern[1:] if negative else pattern):
                included = not negative
        if included:
            return True
    return False


class WorkflowPolicy(unittest.TestCase):
    def test_documentation_only_never_starts_native_builds(self):
        for path in ('CHANGELOG.md', 'README.md', 'AGENTS.md', 'HACKING.md',
                     'docs/manifest.json', 'docs/impl/build-system.md',
                     'scripts/docs/validate-manifest.py',
                     'skills/con-terminal/SKILL.md', 'postmortem/incident.md'):
            for event in ('push', 'pull_request'):
                for name in HEAVY:
                    with self.subTest(path=path, event=event, workflow=name):
                        self.assertFalse(triggered(name, [path], event))
                self.assertTrue(triggered('ci-metadata.yml', [path], event))

    def test_signed_roundtrip_runs_in_macos_packaging(self):
        files = ['scripts/macos/test-sparkle-patch.py', 'scripts/macos/test-sparkle-patch.m',
                 'scripts/macos/test-signed-roundtrip.py', 'scripts/macos/test-homebrew-cask.rb',
                 'scripts/macos/test-homebrew-switch.py', 'docs/impl/macos-release.md']
        for event in ('push', 'pull_request'):
            self.assertTrue(triggered('ci-macos-packaging.yml', files, event))
            self.assertFalse(triggered('ci-portable.yml', files, event))
            for other in ('crates/con-app/src/main.rs', 'scripts/macos/test-dmg.sh'):
                self.assertTrue(triggered('ci-portable.yml', files + [other], event))

    def test_mixed_code_and_changelog_still_runs_real_checks(self):
        for event in ('push', 'pull_request'):
            for path in ('crates/con-app/src/main.rs', 'crates/con-terminal/src/lib.rs',
                         'Cargo.lock', 'mise.toml', 'assets/icons/phosphor/check.svg'):
                for name in ('ci-portable.yml', 'e2e.yml'):
                    with self.subTest(path=path, event=event, workflow=name):
                        self.assertTrue(triggered(name, ['CHANGELOG.md', path], event))

    def test_flatpak_tracks_real_build_and_packaging_inputs(self):
        for path in ('crates/con-ghostty/build.rs', '.cargo/config.toml', 'Cargo.toml',
                     'packaging/flatpak/aetherpak.yaml', 'scripts/linux/release.sh',
                     'scripts/release/test-flatpak-icon.py'):
            with self.subTest(path=path):
                self.assertTrue(triggered('publish-flatpak.yml', [path]))

    def test_portable_rehearsal_stops_after_local_package_checks(self):
        for platform in ('windows', 'linux'):
            release = workflow(f'release-{platform}.yml')
            self.assertIn('workflow_dispatch', release['on'])
            self.assertEqual(release['permissions'], {'contents': 'read'})
            jobs = release['jobs']
            self.assertEqual(set(jobs), {'build', 'publish', 'update-appcast'})
            tag_only = "github.event_name == 'push' && github.ref_type == 'tag'"
            for name in ('publish', 'update-appcast'):
                self.assertEqual(jobs[name]['if'], tag_only)
                self.assertEqual(jobs[name]['permissions'], {'contents': 'write'})
            build = jobs['build']
            self.assertNotIn('permissions', build)
            self.assertEqual(build['if'], "github.event_name == 'push' || "
                             "(github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main')")
            upload, = [s for s in build['steps']
                       if s.get('uses', '').startswith('actions/upload-artifact@')]
            self.assertEqual(upload['if'], tag_only)
            self.assertLess(next(i for i, s in enumerate(build['steps']) if s.get('id') == 'package'),
                            build['steps'].index(upload))
            if platform == 'windows':
                self.assertIn('git checkout --detach "$env:GITHUB_SHA"', build['steps'][0]['run'])
            self.check_release_metadata(build)

    def check_release_metadata(self, job):
        meta, = [s for s in job['steps'] if s.get('id') == 'meta']
        with tempfile.TemporaryDirectory() as d:
            output = Path(d) / 'output'
            for event, ref, version, channel in [
                ('workflow_dispatch', 'main', '1.0.0', 'stable'),
                ('push', 'v1.0.1', '1.0.1', 'stable'),
                ('push', 'v0.1.0-beta.256', '0.1.0-beta.256', 'beta'),
                ('push', 'v0.1.0-dev.3', '0.1.0-dev.3', 'dev'),
            ]:
                output.write_text('')
                subprocess.run(['bash', '-eu', '-c', meta['run']], check=True,
                               env=dict(os.environ, GITHUB_EVENT_NAME=event,
                                        GITHUB_REF_NAME=ref, GITHUB_OUTPUT=str(output)))
                self.assertEqual(output.read_text().splitlines(),
                                 ['version=' + version, 'channel=' + channel])

    def test_notarization_rehearsal_cannot_publish_a_signed_candidate(self):
        release = workflow('release-macos.yml')
        self.assertIn('workflow_dispatch', release['on'])
        self.assertEqual(release['permissions'], {'contents': 'read'})
        jobs = release['jobs']
        self.assertEqual(set(jobs), {'build', 'package', 'publish', 'update-appcast'})
        for name in ('publish', 'update-appcast'):
            self.assertEqual(jobs[name]['if'],
                         "github.event_name == 'push' && github.ref_type == 'tag'")
        for job in ('build', 'package'):
            self.assertNotIn('permissions', jobs[job])
            self.assertIn("github.ref == 'refs/heads/main'", jobs[job]['if'])
            self.check_release_metadata(jobs[job])
        package = jobs['package']['steps']
        run, = [s for s in package if 'test-signed-roundtrip.py' in s.get('run', '')]
        self.assertEqual(run['if'], "github.event_name == 'workflow_dispatch' && matrix.arch == 'arm64'")
        self.assertNotIn('env', run)
        self.assertNotIn('secrets.', run['run'])
        self.assertIn('--install-dmgs --to-stable --overlap', run['run'])
        self.assertLess(run['run'].index('security delete-keychain'),
                        run['run'].index('test-homebrew-switch.py'))
        self.assertLess(run['run'].index('security delete-keychain'), run['run'].index('curl '))
        self.assertLess(run['run'].index('shasum '), run['run'].index('python3 '))
        self.assertGreater(package.index(run), next(i for i, step in enumerate(package)
                                                  if 'verify-artifacts.sh' in step.get('run', '')))
        upload, = [s for s in jobs['package']['steps']
                   if s.get('uses', '').startswith('actions/upload-artifact')]
        self.assertEqual(upload['if'], "github.event_name == 'push'")
        self.assertIn("github.event.workflow_run.event == 'push'",
                      workflow('release-finalize.yml')['jobs']['finalize']['if'])

    def test_rc_push_cannot_trigger_public_delivery(self):
        for name in ('docs-website-rebuild.yml', 'release-finalize.yml', 'mobile-companions.yml',
                     'release-macos.yml', 'release-windows.yml', 'release-linux.yml',
                     'publish-flatpak.yml'):
            with self.subTest(workflow=name):
                self.assertFalse(triggered(name, [], ref='v1.0.0-rc.1', tag=True))

    def test_unknown_channels_cannot_start_publishers(self):
        for name in ('release-macos.yml', 'release-linux.yml', 'release-windows.yml',
                     'publish-flatpak.yml'):
            for tag in ('v1.0.0-rc.1', 'v1.0.0-preview', 'v1.0.0-beta.', 'v1.0',
                        'v1x0x0', 'v1.0.0-dev.12-rc.1', 'version'):
                with self.subTest(workflow=name, tag=tag):
                    self.assertFalse(triggered(name, [], ref=tag, tag=True))

    def test_flatpak_tag_resolution_including_manual_dispatch(self):
        step = workflow('publish-flatpak.yml')['jobs']['release-channel']['steps'][0]
        script = step['run'].replace('${{ github.event_name }}', 'workflow_dispatch')
        script = script.replace('${{ github.ref_type }}', 'tag')
        for tag, channel in [('v1.0.0', 'stable'), ('v0.1.0-beta.252', 'beta'),
                             ('v10.11.12-dev.3', 'dev'), ('v1.0.0-rc.1', None)]:
            with self.subTest(tag=tag), tempfile.TemporaryDirectory() as d:
                output = Path(d) / 'output'
                result = subprocess.run(['bash', '-c', script], capture_output=True,
                                        env=dict(os.environ, GITHUB_REF_NAME=tag,
                                                 GITHUB_OUTPUT=str(output)))
                if channel:
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual(output.read_text().strip(), f'channel={channel}')
                else:
                    self.assertNotEqual(result.returncode, 0)
                    self.assertFalse(output.exists())

    def test_release_tags_are_never_filtered_by_changed_files(self):
        for name in ('release-macos.yml', 'release-windows.yml', 'release-linux.yml',
                     'publish-flatpak.yml'):
            for tag in ('v0.1.0-beta.172', 'v0.1.0', 'v0.1.0-dev.1'):
                if name == 'publish-flatpak.yml' and tag == 'v0.1.0':
                    self.assertFalse(triggered(name, [], ref=tag, tag=True))
                    continue
                with self.subTest(workflow=name, tag=tag):
                    self.assertTrue(triggered(name, ['CHANGELOG.md'], ref=tag, tag=True))
                    self.assertTrue(triggered(name, [], ref=tag, tag=True))

    def test_flatpak_manual_and_scheduled_publication_remain_available(self):
        for event in ('schedule', 'workflow_dispatch'):
            self.assertTrue(triggered('publish-flatpak.yml', [], event))

    def test_checks_supersede_only_the_same_workflow_and_pr_or_ref(self):
        for name in (*HEAVY[:-1], 'ci-metadata.yml'):
            concurrency = workflow(name)['concurrency']
            self.assertEqual(concurrency['cancel-in-progress'], 'true')
            self.assertIn('github.workflow', concurrency['group'])
            self.assertIn('github.event.pull_request.number || github.ref', concurrency['group'])

    def test_release_publishers_are_not_auto_cancelled(self):
        for name in ('release-macos.yml', 'release-windows.yml', 'release-linux.yml',
                     'release-finalize.yml', 'publish-flatpak.yml'):
            self.assertNotEqual(workflow(name).get('concurrency', {}).get('cancel-in-progress'), 'true')

    def test_changelog_still_rebuilds_the_public_documentation(self):
        self.assertTrue(triggered('docs-website-rebuild.yml', ['CHANGELOG.md']))

    def test_workflow_only_changes_do_not_compile_the_application(self):
        for path in sorted((ROOT / ".github/workflows").glob("*.yml")):
            relative = path.relative_to(ROOT).as_posix()
            for event in ("push", "pull_request"):
                self.assertTrue(triggered("ci-metadata.yml", [relative], event))
                for name in HEAVY:
                    if name == "ci-macos-packaging.yml":
                        continue  # Small shell/Ruby fixture checks are intentional.
                    with self.subTest(path=relative, event=event, workflow=name):
                        self.assertFalse(triggered(name, [relative], event))

    def test_workflow_lint_is_part_of_the_lightweight_lane(self):
        steps = workflow("ci-metadata.yml")["jobs"]["validate"]["steps"]
        self.assertTrue(any("github.com/rhysd/actionlint/cmd/actionlint@v1.7.12"
                            in step.get("run", "") for step in steps))

    def test_native_checks_remain_manually_available(self):
        for name in ("ci-portable.yml", "e2e.yml", "ci-macos-ghostty.yml"):
            self.assertTrue(triggered(name, [], "workflow_dispatch"))

    def test_metadata_tests_do_not_trigger_native_builds(self):
        for path in ('.github/tests/test_workflow_policy.py', '.github/workflows/ci-metadata.yml'):
            self.assertTrue(triggered('ci-metadata.yml', [path], 'pull_request'))
            for name in HEAVY:
                self.assertFalse(triggered(name, [path], 'pull_request'))


if __name__ == '__main__':
    unittest.main()
