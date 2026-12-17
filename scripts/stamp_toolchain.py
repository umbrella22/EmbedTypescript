#!/usr/bin/env python3
"""Apply an embedts-v tag to a disposable distribution checkout, never to Git."""
import argparse
import json
from pathlib import Path
import re
import tomllib


NUMBER = r'(?:0|[1-9][0-9]*)'
IDENTIFIER = rf'(?:{NUMBER}|[0-9]*[A-Za-z-][A-Za-z0-9-]*)'
# Build metadata is not part of the version in an npm archive name.
TAG = re.compile(rf'embedts-v({NUMBER}\.{NUMBER}\.{NUMBER}(?:-{IDENTIFIER}(?:\.{IDENTIFIER})*)?)')


def stamp(root, tag):
    match = TAG.fullmatch(tag)
    if not match:
        raise ValueError('expected embedts-vMAJOR.MINOR.PATCH with optional prerelease')
    version = match[1]
    old = tomllib.loads((root / 'Cargo.toml').read_text())['workspace']['package']['version']
    changes = {}

    def replace(path, prefix):
        # Only edit the named field. Never re-resolve dependencies or rewrite
        # unrelated registry packages that happen to share the same version.
        file = root / path
        source = changes[file] if file in changes else file.read_text()
        updated, count = re.subn(rf'({prefix}){re.escape(old)}"', rf'\g<1>{version}"',
                                 source, flags=re.MULTILINE)
        if count != 1:
            raise ValueError(f'{path}: expected exactly one matching version {old} for {prefix}')
        changes[file] = updated

    replace('Cargo.toml', r'^\[workspace\.package\]\nversion = "')
    replace('crates/builder/Cargo.toml', r'^embedts-runtime = \{ [^\n]*?version = "=')
    for lock in ('Cargo.lock', 'tests/integration/headless/Cargo.lock', 'tests/integration/ui-host/Cargo.lock'):
        for name in ('embedts-builder', 'embedts-runtime'):
            replace(lock, rf'^name = "{name}"\nversion = "')
    for path in ('embedts-toolchain.json', 'packages/builder/package.json', 'packages/sdk/package.json'):
        replace(path, r'^  "version": "')
        if json.loads(changes[root / path])['version'] != version:
            raise ValueError(f'{path}: mismatched toolchain version')

    # Validate every pin before modifying any file.
    for file, contents in changes.items():
        file.write_text(contents)
    print(f'Toolchain distribution: {old} -> {version}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('tag')
    stamp(Path(__file__).resolve().parents[1], parser.parse_args().tag)
