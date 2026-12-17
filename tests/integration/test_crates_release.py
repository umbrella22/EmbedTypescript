"""Offline checks of publication policy. Never use real registry credentials."""
import io
import os
from pathlib import Path
import sys
import tarfile
import unittest
from unittest.mock import call, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
import release_crates as release


def package(version, source=b'pub fn demo() {}', dependency='1', extra=None):
    buf = io.BytesIO()
    manifest = (f'[package]\nname="embedts-device"\nversion="{version}"\n'
                f'[dependencies]\nexample="{dependency}"\n').encode()
    with tarfile.open(fileobj=buf, mode='w:gz') as archive:
        files = {'Cargo.toml': manifest, 'src/lib.rs': source} | (extra or {})
        for path, data in files.items():
            info = tarfile.TarInfo(f'embedts-device-{version}/{path}')
            info.size = len(data)
            archive.addfile(info, io.BytesIO(data))
    return buf.getvalue()


class CrateRelease(unittest.TestCase):
    def test_compare_registry_sources_not_git_or_version_only(self):
        old = package('0.1.0')
        record = {'cksum': release.digest(old), 'yanked': False}
        with patch.object(release, 'index', return_value={'0.1.0': record}), \
                patch.object(release, 'get', return_value=old):
            self.assertFalse(release.pending('embedts-device', '0.1.0',
                                             package('0.1.0', extra={'.cargo_vcs_info.json': b'{}'})))
            with self.assertRaisesRegex(ValueError, 'different contents'):
                release.pending('embedts-device', '0.1.0', package('0.1.0', source=b'new'))
            with self.assertRaisesRegex(ValueError, 'version-only'):
                release.pending('embedts-device', '0.1.1', package('0.1.1'))
            self.assertTrue(release.pending('embedts-device', '0.1.1', package('0.1.1', dependency='2')))
            with self.assertRaisesRegex(ValueError, 'unexpected package'):
                release.pending('embedts-device', '0.1.1', package('0.1.1', extra={'learn/note': b''}))
            record['cksum'] = 'wrong'
            with self.assertRaisesRegex(ValueError, 'bad registry checksum'):
                release.pending('embedts-device', '0.1.1', package('0.1.1'))

    def test_version_order_and_distinct_tag_channels(self):
        versions = {'embedts-builder': '1.0.0-dev.2', 'embedts-device': '0.1.1'}
        plan = {'embedts-builder': 'sha'}
        release.check_tag('crates-v1.0.0-dev.2', versions, plan)
        for tag in ['embedts-v1.0.0-dev.2', 'sdk-v1.0.0-dev.2', 'crates-v0.1.1', 'crates-v1.0.0/x']:
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                release.check_tag(tag, versions, plan)
        order = ['1.0.0-dev.2', '1.0.0-dev.10', '1.0.0', '1.1.0-alpha']
        self.assertEqual(sorted(reversed(order), key=release.version_key), order)

    def test_no_manual_publish_moved_tag_or_off_main_commit(self):
        tag = 'crates-v1.0.0'
        env = dict(GITHUB_SHA='abc', GITHUB_EVENT_NAME='push', GITHUB_REPOSITORY=release.REPO,
                   GITHUB_REF='refs/tags/' + tag)
        for event, sha, status in [('workflow_dispatch', 'abc', 'ahead'),
                                   ('push', 'def', 'ahead'), ('push', 'abc', 'diverged')]:
            with patch.dict(os.environ, env | {'GITHUB_EVENT_NAME': event}), \
                    patch.object(release.subprocess, 'check_output', return_value='abc'), \
                    patch.object(release, 'api', side_effect=[{'sha': sha}, {'status': status}]), \
                    self.assertRaises(ValueError):
                release.check_commit(tag)

    def test_retry_skips_confirmed_uploads_and_preserves_dependency_order(self):
        versions = dict.fromkeys(release.ORDER, '1.0.0')
        sha = release.digest(b'bytes')
        plan = dict.fromkeys(reversed(release.ORDER), sha)
        found = {'1.0.0': {'cksum': sha, 'yanked': False}}
        with patch.object(release, 'index', side_effect=[found, found] + [{}, found] * 3), \
                patch.object(release, 'archive', return_value=b'bytes'), \
                patch.object(release, 'cargo') as cargo:
            release.publish('.', versions, plan)
            self.assertEqual(cargo.call_args_list, [call('.', cmd, '-p', name, '--no-verify')
                                                    for name in release.ORDER[1:]
                                                    for cmd in ('package', 'publish')])

    def test_mismatch_stops_before_next_package(self):
        versions = dict.fromkeys(release.ORDER, '1.0.0')
        plan = dict.fromkeys(release.ORDER, 'expected')
        for state in [{}, {'1.0.0': {'cksum': 'other', 'yanked': False}},
                      {'1.0.0': {'cksum': 'expected', 'yanked': True}}]:
            with patch.object(release, 'index', return_value=state), \
                    patch.object(release, 'archive', return_value=b'changed'), \
                    patch.object(release, 'cargo') as cargo:
                with self.assertRaises(ValueError):
                    release.publish('.', versions, plan)
                self.assertFalse(any(c.args[1] == 'publish' for c in cargo.call_args_list))
