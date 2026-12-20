"""Exercise the GitHub release gates without credentials or network access."""
import hashlib
import io
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
import release_toolchain as release


class ToolchainRelease(unittest.TestCase):
    def test_only_matching_changelog_section_is_included(self):
        with tempfile.TemporaryDirectory() as temp, patch.object(
                release, 'CHANGELOG', Path(temp) / 'CHANGELOG.md'):
            self.assertEqual(release.release_changes('1.2.3'), '')
            release.CHANGELOG.write_text(
                '# Changes\n## 1.2.3-dev.30 — 2026-12-21\nNewer\n'
                '## 1.2.3-dev.3 — 2026-12-20\n\n### 升级\nRebuild\n\n'
                '## 1.2.3-dev.2 — 2026-12-19\nOlder\n', encoding='utf-8')
            self.assertEqual(release.release_changes('1.2.3-dev.3'),
                             '### 升级\nRebuild\n\n### Downloads\n\n')
            self.assertEqual(release.release_changes('1.2.3'), '')

    def test_only_successful_toolchain_tag_pushes_on_main(self):
        run = dict(head_branch='embedts-v1.2.3', head_sha='abc', event='push', conclusion='success',
                   path='.github/workflows/toolchain.yml', head_repository={'full_name': release.REPO})
        with patch.object(release, 'api', side_effect=[run, {'status': 'ahead'}]):
            self.assertEqual(release.tag_build(123), ('embedts-v1.2.3', 'abc', '1.2.3'))
        for change in [dict(head_branch='sdk-v1.2.3'), dict(event='workflow_dispatch'),
                       dict(conclusion='failure'), dict(path='.github/workflows/checks.yml'),
                       dict(head_repository={'full_name': 'fork/repo'}), {}]:
            with self.subTest(change=change), patch.object(
                    release, 'api', side_effect=[run | change, {'status': 'diverged'}]):
                with self.assertRaises(ValueError):
                    release.tag_build(123)

    def test_successful_branch_checks_cannot_mask_a_failed_tag(self):
        results = [{'head_branch': branch, 'status': 'completed', 'conclusion': status, 'html_url': ''}
                   for branch, status in [('main', 'success'), ('embedts-v1.2.3', 'failure')]]
        with patch.object(release, 'api', return_value={'workflow_runs': results}):
            with self.assertRaisesRegex(ValueError, 'checks did not pass'):
                release.wait_for_checks('embedts-v1.2.3', 'abc')

    def test_rejects_tampered_or_wrongly_named_artifacts(self):
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, 'w') as archive:
            archive.writestr('unexpected.tar.gz', b'unexpected')
        data = buf.getvalue()
        artifacts = [dict(name='embedts-' + platform, id=i, expired=False, digest='wrong')
                     for i, platform in enumerate((*release.PLATFORMS, 'source-packages'))]
        listing = {'total_count': len(artifacts), 'artifacts': artifacts}
        with tempfile.TemporaryDirectory() as temp, patch.object(release, 'api', return_value=listing), \
                patch.object(release, 'request', return_value=data):
            with self.assertRaisesRegex(ValueError, 'digest mismatch'):
                release.stage(Path(temp), 123, '1.2.3')
            artifacts[0]['digest'] = 'sha256:' + hashlib.sha256(data).hexdigest()
            with self.assertRaisesRegex(ValueError, 'archive contents'):
                release.stage(Path(temp), 123, '1.2.3')
            self.assertFalse(list(Path(temp).iterdir()))

    def test_prerelease_flags_and_no_overwrites(self):
        for version, preview in [('1.2.3-dev.2', True), ('1.2.3', False)]:
            tag = 'embedts-v' + version
            current = dict(draft=False, prerelease=preview, html_url=tag,
                           assets=[dict(name='SHA256SUMS', digest='sha256:abc')])
            args = (Path('.'), tag, version, {'SHA256SUMS': 'abc'}, 123)
            missing = subprocess.CalledProcessError(1, 'gh', output=b'{"status":"404"}')
            with patch.object(release, 'api', side_effect=[missing, current, current, current]), \
                    patch.object(subprocess, 'run') as gh:
                release.publish(*args)
                command = gh.call_args.args[0]
                self.assertIn('--verify-tag', command)
                self.assertEqual('--prerelease' in command, preview)
                self.assertEqual('--latest=false' in command, preview)
                release.publish(*args)
                current['assets'][0]['digest'] = 'sha256:other'
                with self.assertRaisesRegex(ValueError, 'refusing to overwrite'):
                    release.publish(*args)
                gh.assert_called_once()
