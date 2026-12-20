#!/usr/bin/env python3
"""Promote a tested tag build to GitHub Releases. Read-only unless --publish is set."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import time
import zipfile

from stamp_toolchain import TAG


REPO = 'umbrella22/EmbedTypescript'
PLATFORMS = ('darwin-arm64', 'darwin-x64', 'linux-x64')
CHANGELOG = Path(__file__).resolve().parents[1] / 'CHANGELOG.md'


def release_changes(version):
    # Use only the matching section from the trusted main checkout. Older
    # toolchain tags without an entry still get the installation instructions.
    if CHANGELOG.is_file():
        for section in ('\n' + CHANGELOG.read_text(encoding='utf-8')).split('\n## ')[1:]:
            heading, _, body = section.partition('\n')
            if heading.partition(' — ')[0] == version and body.strip():
                return body.strip() + '\n\n### Downloads\n\n'
    return ''


def request(path):
    return subprocess.check_output(['gh', 'api', f'repos/{REPO}/{path}'])


def api(path):
    return json.loads(request(path))


def tag_build(run_id):
    run = api(f'actions/runs/{run_id}')
    tag, sha = run['head_branch'], run['head_sha']
    match = TAG.fullmatch(tag or '')
    if not (match and run['event'] == 'push' and run['conclusion'] == 'success'
            and run['head_repository']['full_name'] == REPO
            and run['path'] == '.github/workflows/toolchain.yml'):
        raise ValueError('expected a successful toolchain tag push from this repository')
    if api(f'compare/{sha}...main?per_page=1')['status'] not in ('ahead', 'identical'):
        raise ValueError('tagged commit is not on main')
    return tag, sha, match[1]


def wait_for_checks(tag, sha):
    # The tag and main can have the same SHA. Only accept the tag's own checks.
    path = f'actions/workflows/checks.yml/runs?event=push&head_sha={sha}&per_page=100'
    for _ in range(60):
        run = next((r for r in api(path)['workflow_runs'] if r['head_branch'] == tag), None)
        if run and run['status'] == 'completed':
            if run['conclusion'] != 'success':
                raise ValueError(f"tag checks did not pass: {run['html_url']}")
            return
        time.sleep(20)
    raise TimeoutError('tag checks not complete; retry publishing after they pass')


def stage(root, run_id, version):
    expected = {f'embedts-{p}': [f'embedts-{version}-{p}.tar.gz'] for p in PLATFORMS}
    expected['embedts-source-packages'] = [f'embedts-{p}-{version}.tgz' for p in ('builder', 'sdk')]
    listing = api(f'actions/runs/{run_id}/artifacts')
    artifacts = {a['name']: a for a in listing['artifacts']}
    if listing['total_count'] != len(expected) or artifacts.keys() != expected.keys():
        raise ValueError('unexpected or missing toolchain artifacts')

    hashes = {}
    for name, filenames in expected.items():
        artifact = artifacts[name]
        if artifact['expired']:
            raise ValueError(f'expired artifact: {name}')
        data = request(f"actions/artifacts/{artifact['id']}/zip")
        if artifact['digest'] != 'sha256:' + hashlib.sha256(data).hexdigest():
            raise ValueError(f'artifact digest mismatch: {name}')
        # No extractall, tar extraction or execution of any downloaded code.
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            if sorted(archive.namelist()) != sorted(filenames):
                raise ValueError(f'unexpected archive contents: {name}')
            for filename in filenames:
                payload = archive.read(filename)
                if not payload:
                    raise ValueError(f'empty asset: {filename}')
                (root / filename).write_bytes(payload)
                hashes[filename] = hashlib.sha256(payload).hexdigest()
    sums = ''.join(f'{digest}  {name}\n' for name, digest in sorted(hashes.items())).encode()
    (root / 'SHA256SUMS').write_bytes(sums)
    hashes['SHA256SUMS'] = hashlib.sha256(sums).hexdigest()
    return hashes


def verify_release(release, hashes, prerelease):
    assets = {a['name']: a['digest'] for a in release['assets']}
    if (release['draft'] or release['prerelease'] != prerelease
            or assets != {name: 'sha256:' + digest for name, digest in hashes.items()}):
        raise ValueError('release metadata or bytes differ; refusing to overwrite assets')
    print(release['html_url'])


def publish(root, tag, version, hashes, run_id):
    prerelease = '-' in version
    path = f'releases/tags/{tag}'
    try:
        release = api(path)
    except subprocess.CalledProcessError as error:
        if not error.output or str(json.loads(error.output).get('status')) != '404':
            raise
        notes = release_changes(version) + (
            f'Download the **.tar.gz** for your platform and verify it against **SHA256SUMS**. '
            'Extract it into an empty directory. Keep the native CLI beside the included SDK. '
            'See README.md inside the kit for the first app.\n\n'
            'The two .tgz files are optional local packages for the Node.js launcher and SDK. '
            'Registry packages are published by separate workflows.\n\n'
            f'[Verified toolchain build](https://github.com/{REPO}/actions/runs/{run_id})'
        )
        flags = ['--prerelease', '--latest=false'] if prerelease else []
        subprocess.run(['gh', 'release', 'create', tag, '--repo', REPO, '--verify-tag',
                        '--title', f'EmbedTS {version}', '--notes', notes, *flags,
                        *(root / name for name in hashes)], check=True)
        release = api(path)
    verify_release(release, hashes, prerelease)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('run_id', type=int)
    parser.add_argument('--publish', action='store_true')
    args = parser.parse_args()
    tag, sha, version = tag_build(args.run_id)
    wait_for_checks(tag, sha)
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        hashes = stage(root, args.run_id, version)
        if api(f'commits/refs/tags/{tag}')['sha'] != sha:
            raise ValueError('tag moved since the build')
        print(tag, sha, (root / 'SHA256SUMS').read_text(), sep='\n')
        if args.publish:
            publish(root, tag, version, hashes, args.run_id)
