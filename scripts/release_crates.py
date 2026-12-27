#!/usr/bin/env python3
"""Rehearse the published Rust dependency graph outside Git. Never upload by default."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import time
import tomllib

from release_toolchain import REPO, api, wait_for_checks
from stamp_toolchain import TAG

ROOT = Path(__file__).resolve().parents[1]
ORDER = ('embedts-device', 'embedts-runtime', 'embedts-ui-rslvgl', 'embedts-builder')


def get(url):
    return subprocess.check_output(['curl', '-fsS', '--retry', '3', '--max-time', '30', url])


def index(name):
    rows = get(f'https://index.crates.io/em/be/{name}').splitlines()
    return {r['vers']: r for r in map(json.loads, rows)}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def payload(data, name, version):
    """Compare shipped sources and effective requirements, not Git or Cargo metadata."""
    files = {}
    prefix = f'{name}-{version}/'
    with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as archive:
        for member in archive:
            path = member.name.removeprefix(prefix)
            if (not member.isfile() or path == member.name or path in files
                    or set(Path(path).parts) & {'..', 'learn', 'devdocs', 'artifacts'}):
                raise ValueError(f'unexpected package entry: {member.name}')
            files[path] = archive.extractfile(member).read()
    manifest = tomllib.loads(files['Cargo.toml'].decode())
    package = manifest['package']
    if package['name'] != name or package.pop('version') != version:
        raise ValueError(f'wrong package identity: {name}@{version}')
    files['Cargo.toml'] = manifest
    for generated in ('.cargo_vcs_info.json', 'Cargo.toml.orig'):
        files.pop(generated, None)
    # cargo install --locked uses the binary package's lock. A library's
    # generated lock does not constrain its consumers.
    if name == 'embedts-builder':
        files['Cargo.lock'] = tomllib.loads(files['Cargo.lock'].decode())
    else:
        files.pop('Cargo.lock', None)
    return files


def version_key(version):
    # Same SemVer subset as toolchain tags; numeric pre-release parts sort numerically.
    if not TAG.fullmatch('embedts-v' + version):
        raise ValueError(f'unsupported version: {version}')
    core, _, pre = version.partition('-')
    parts = tuple((0, int(p)) if p.isdigit() else (1, p) for p in pre.split('.'))
    return tuple(map(int, core.split('.'))), not pre, parts


def pending(name, version, data):
    records = index(name)
    previous = max(records, key=version_key)
    if version_key(version) < version_key(previous) or records.get(version, {}).get('yanked'):
        raise ValueError(f'refusing old or yanked {name}@{version}')
    old = get(f'https://static.crates.io/crates/{name}/{name}-{previous}.crate')
    if digest(old) != records[previous]['cksum']:
        raise ValueError(f'bad registry checksum for {name}@{previous}')
    changed = payload(old, name, previous) != payload(data, name, version)
    if previous == version:
        if changed:
            raise ValueError(f'{name}@{version} exists with different contents; bump the version')
        return False
    # Builder embeds runtime sources and requires its exact version, even on CLI-only updates.
    if not changed and name != 'embedts-runtime':
        raise ValueError(f'{name}: refusing a version-only update')
    return True


def prepare(root):
    # Only tracked engine files. Temporarily combine the separate adapter workspace
    # so Cargo's own dry-run registry can resolve not-yet-published dependencies.
    tracked = subprocess.check_output(['git', 'ls-files', '-z', '--', 'Cargo.toml', 'Cargo.lock',
                                       'rust-toolchain.toml', 'crates'], cwd=ROOT).decode().split('\0')
    for path in filter(None, tracked):
        if (ROOT / path).is_symlink() or set(Path(path).parts) & {'learn', 'devdocs', 'artifacts'}:
            raise ValueError(f'not a release input: {path}')
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / path, root / path)
    workspace = root / 'Cargo.toml'
    ui = root / 'crates/ui-rslvgl/Cargo.toml'
    text = workspace.read_text().replace('"crates/ui-rslvgl", ', '')
    workspace.write_text(text.replace('members = [', 'members = ["crates/ui-rslvgl", '))
    ui.write_text(ui.read_text().removeprefix('[workspace]\n'))
    metadata = json.loads(subprocess.check_output(
        ['cargo', 'metadata', '--locked', '--no-deps', '--format-version=1'], cwd=root))
    packages = {p['name']: p for p in metadata['packages']}
    if set(packages) != set(ORDER):
        raise ValueError('unexpected workspace membership')
    versions = {name: packages[name]['version'] for name in ORDER}
    for i, name in enumerate(ORDER):
        for dep in packages[name]['dependencies']:
            if not dep.get('path'):
                continue
            other = dep['name']
            if (other not in ORDER[:i] or dep['req'] == '*'
                    or (other == 'embedts-runtime' and dep['req'] != '=' + versions[other])):
                raise ValueError(f'{name}: check order and minimum version for {other}')
    if versions['embedts-runtime'] != versions['embedts-builder']:
        raise ValueError('runtime and builder must match')
    return versions


def cargo(root, command, *args):
    env = os.environ.copy()
    env.pop('GH_TOKEN', None)
    if command != 'publish' or '--dry-run' in args:
        env.pop('CARGO_REGISTRY_TOKEN', None)
    subprocess.run(['cargo', command, '--registry', 'crates-io', '--locked', *args],
                   cwd=root, env=env, check=True)


def archive(root, name, version):
    return (root / 'target/package' / f'{name}-{version}.crate').read_bytes()


def release_scope(tag, versions):
    # A CLI-only retry must use published dependencies, even when their
    # versions coincide with the CLI release. Never move the original tag.
    if tag and tag.endswith('+builder'):
        builder = 'embedts-builder'
        if builder not in versions or tag != f'crates-v{versions[builder]}+builder':
            raise ValueError('builder tag must match the CLI version')
        return {builder: versions[builder]}
    # A tag unique to the standalone UI adapter must never ship the toolchain.
    adapter = 'embedts-ui-rslvgl'
    matches = [name for name, version in versions.items() if tag == f'crates-v{version}']
    if matches == [adapter]:
        return {adapter: versions[adapter]}
    return versions


def rehearse(root, versions, tag=None):
    selected = release_scope(tag, versions)
    packages = ['--workspace'] if selected == versions else ['-p', next(iter(selected))]
    cargo(root, 'package', *packages, '--no-verify')
    plan = {}
    for name, version in selected.items():
        # Only the CLI ships a consumer lock. A rebuilt library can have
        # identical sources but a different generated lock and checksum.
        # Keep unpublished dependencies local and resolve skipped ones
        # from the registry, just as the dry run and final upload will.
        if name == 'embedts-builder' and len(plan) < len(selected) - 1:
            pending_packages = [arg for pkg in (*plan, name) for arg in ('-p', pkg)]
            cargo(root, 'package', *pending_packages, '--no-verify')
        data = archive(root, name, version)
        if pending(name, version, data):
            plan[name] = digest(data)
        print('publish' if name in plan else 'skip', name, version, digest(data), flush=True)
    if plan:
        selection = [arg for name in plan for arg in ('-p', name)]
        cargo(root, 'publish', '--dry-run', '--all-features', *selection)
    return plan


def check_tag(tag, versions, plan):
    if not tag or not tag.startswith('crates-v'):
        raise ValueError('expected crates-v<version>')
    version = tag.removeprefix('crates-v').removesuffix('+builder')
    version_key(version)
    if not set(plan) <= set(release_scope(tag, versions)):
        raise ValueError('package outside the tag release scope')
    if version not in {versions[name] for name in plan or versions}:
        raise ValueError('tag must match a release version')


def check_commit(tag):
    sha = os.environ['GITHUB_SHA']
    if (os.environ['GITHUB_EVENT_NAME'] != 'push' or os.environ['GITHUB_REPOSITORY'] != REPO
            or os.environ['GITHUB_REF'] != 'refs/tags/' + tag
            or subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip() != sha
            or api(f'commits/refs/tags/{tag}')['sha'] != sha
            or api(f'compare/{sha}...main?per_page=1')['status'] not in ('ahead', 'identical')):
        raise ValueError('expected an unchanged tag push on main in the upstream repository')


def confirm(name, version, expected):
    for _ in range(30):
        row = index(name).get(version)
        if row:
            if row['yanked'] or row['cksum'] != expected:
                raise ValueError(f'published checksum or status mismatch: {name}@{version}')
            print(f'confirmed {name}@{version} {expected}', flush=True)
            return
        time.sleep(5)
    raise TimeoutError(f'index not ready: {name}@{version}; retry the same tag run')


def publish(root, versions, plan):
    if not plan or not set(plan) <= set(ORDER):
        raise ValueError('invalid verified package list')
    for name, version in versions.items():
        if name not in plan:
            continue
        if version not in index(name):
            # Resolve against the real registry before uploading. Never build or run
            # dependencies in the job holding the short-lived publishing credential.
            cargo(root, 'package', '-p', name, '--no-verify')
            if digest(archive(root, name, version)) != plan[name]:
                raise ValueError(f'{name}: package differs from rehearsal')
            cargo(root, 'publish', '-p', name, '--no-verify')
        confirm(name, version, plan[name])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--tag')
    parser.add_argument('--publish', action='store_true')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='embedts-crates-') as directory:
        root = Path(directory)
        os.environ['CARGO_TARGET_DIR'] = str(root / 'target')
        versions = prepare(root)
        if args.publish:
            plan = json.loads(os.environ['VERIFIED_PLAN'])
            check_tag(args.tag, versions, plan)
            check_commit(args.tag)
            publish(root, versions, plan)
        else:
            plan = rehearse(root, versions, args.tag)
            if args.tag:
                check_tag(args.tag, versions, plan)
                if os.environ.get('GITHUB_EVENT_NAME') == 'push':
                    check_commit(args.tag)
                    wait_for_checks(args.tag, os.environ['GITHUB_SHA'])
            if os.environ.get('GITHUB_OUTPUT'):
                with open(os.environ['GITHUB_OUTPUT'], 'a') as output:
                    print('plan=' + json.dumps(plan, sort_keys=True), file=output)


if __name__ == '__main__':
    main()
