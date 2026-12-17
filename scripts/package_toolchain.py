#!/usr/bin/env python3
"""Package one native compiler with its platform, compatibility identity, and checksums."""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import os


def sdk_files(sdk):
    """Use the same public contract and sources in the native kit and npm tarball."""
    exports = json.loads((sdk / 'package.json').read_text())['exports']
    paths = {Path('package.json'), Path('LICENSE'), Path('src/api/jsx.d.ts')}
    for target in exports.values():
        path = Path(target)
        if path.parent != Path('src/api') or path.suffix != '.ts':
            raise ValueError(f'invalid SDK export: {target}')
        paths.add(path)
    for relative in sorted(paths):
        src = sdk / relative
        if src.resolve(strict=True) != sdk.resolve() / relative or not src.is_file():
            raise ValueError(f'invalid SDK file: {relative}')
        yield relative


def standalone(stage):
    """Explicit allowlist: no checked-out assets, build caches or local settings."""
    root = Path(__file__).resolve().parents[1]
    sdk = root / 'packages/sdk'
    files = {root / 'LICENSE': 'LICENSE', root / 'docs/guides/first-app.md': 'README.md',
             root / 'crates/builder/src/preview/ascii.md': 'CANVAS-FONTS.md'}
    for relative in sdk_files(sdk):
        files[sdk / relative] = Path('sdk') / relative
    for relative in ('launcher.json', 'scripts/main.ts'):
        files[root / 'examples/headless' / relative] = Path('examples/headless') / relative
    for relative in ('host.c', 'rust/Cargo.toml', 'rust/Cargo.lock', 'rust/src/main.rs'):
        files[root / 'tests/integration/static' / relative] = Path('examples') / relative
    for source, name in files.items():
        target = stage / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    (stage / 'examples/headless/embedts.workspace.json').write_text('{"sdk":"../../sdk"}\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True, help='new distribution directory')
    parser.add_argument('--standalone', action='store_true', help='also stage the SDK, example hosts and first-app guide')
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    output = args.out.absolute()
    if output.exists():
        raise ValueError(f'output already exists: {output}')
    identity = json.loads(subprocess.check_output([binary, '--version']))
    if identity.get('name') != 'embedts' or identity.get('implementation') != 'rust':
        raise ValueError('expected native embedts compiler identity')
    arch = {'aarch64': 'arm64', 'arm64': 'arm64', 'x86_64': 'x64', 'amd64': 'x64'}.get(platform.machine().lower())
    host = {'darwin': 'darwin', 'linux': 'linux', 'win32': 'win32'}.get(sys.platform)
    if not arch or not host:
        raise ValueError(f'unsupported distribution host: {sys.platform}/{platform.machine()}')
    name = f'embedts-{identity["version"]}-{host}-{arch}'
    filename = name + ('.exe' if host == 'win32' else '')
    output.parent.mkdir(parents=True, exist_ok=True)
    stage = Path(tempfile.mkdtemp(prefix=f'.{output.name}-', dir=output.parent))
    try:
        shutil.copy2(binary, stage / filename)
        digest = hashlib.sha256((stage / filename).read_bytes()).hexdigest()
        manifest = {'format': 'embedts-toolchain-v1', 'platform': host, 'arch': arch,
                    'binary': filename, 'sha256': digest, 'identity': identity}
        (stage / f'{name}.json').write_text(json.dumps(manifest, indent=2) + '\n')
        if args.standalone:
            standalone(stage)
        (stage / 'SHA256SUMS').write_text(''.join(
            f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(stage).as_posix()}\n'
            for p in sorted(stage.rglob('*')) if p.is_file()))
        os.rename(stage, output)
    except BaseException:
        shutil.rmtree(stage)
        raise
    print(output / f'{name}.json')


if __name__ == '__main__':
    main()
