#!/usr/bin/env python3
"""Rehearse a trusted standalone kit outside both the compiler and product trees."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import tempfile

from check_distribution import build_environments, run


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify(root):
    # Compute the list from actual files. Never interpret paths from a checksum file.
    sums = root / 'SHA256SUMS'
    entries = sorted(root.rglob('*'))
    if any(p.is_symlink() or not (p.is_file() or p.is_dir()) for p in entries):
        raise ValueError('unexpected file type in standalone kit')
    expected = ''.join(f'{digest(p)}  {p.relative_to(root).as_posix()}\n'
                       for p in entries if p.is_file() and p != sums)
    if sums.read_text() != expected:
        raise ValueError('invalid or incomplete SHA256SUMS')
    manifest, = root.glob('embedts-*.json')
    info = json.loads(manifest.read_text())
    binary = info['binary']
    if info['format'] != 'embedts-toolchain-v1' or Path(binary).name != binary or not binary:
        raise ValueError('invalid toolchain manifest')
    if digest(root / binary) != info['sha256']:
        raise ValueError('compiler digest mismatch')
    return info


def rehearse(root, env):
    info = verify(root)
    native = root / info['binary']
    empty = {**env, 'PATH': ''}
    _, build = build_environments(root.parent, env)

    def cli(*args, tools=False):
        return run([native, *args], root, build if tools else empty)

    def inspect(path):
        return json.loads(cli('inspect', path))

    assert json.loads(cli('--version')) == info['identity']
    entries = {'counter': 'counter/scripts/main.tsx', 'timer': 'timer/scripts/main.ts',
               'meter': 'meter/scripts/main.ts', 'room': 'room/scripts/main.ts'}
    cli('init', 'counter')
    cli('init', 'timer', '--template', 'headless')
    cli('init', 'meter', '--template', 'extension')
    cli('init', 'room', '--template', 'native')
    # All projects must keep working after removing the installed SDK.
    (root / 'sdk').rename(root / 'sdk-hidden')
    for name, entry in entries.items():
        cli('check', entry)
        paths = json.loads((root / name / 'tsconfig.json').read_text())['compilerOptions']['paths']
        sdk = json.loads((root / name / '.embedts-src/sdk/package.json').read_text())
        for subpath, file in sdk['exports'].items():
            specifier = sdk['name'] + subpath.removeprefix('.')
            assert paths[specifier] == ['./.embedts-src/sdk/' + file.removeprefix('./')]
        assert all(p.startswith('./.embedts-src/') and (root / name / p).is_file()
                   for files in paths.values() for p in files)
    flags = ['--offline', '--locked']
    cli('dev', entries['counter'], '--input', 'counter/.embedts-src/input.json', '--steps', '24',
        '--out', 'replay', *flags, tools=True)
    trace = json.loads((root / 'replay/trace.json').read_text())
    labels = [f['nodes'][1]['text'] for f in trace['frames'] if f['kind'] in ('mount', 'render')]
    assert labels == [f'Count {v} / Double {v*2}' for v in (0, 1, 2, 0)], labels
    assert not trace['meta']['unused_view'] and (root / 'replay/index.html').is_file()
    cli('dev', entries['timer'], '--out', 'ticks', *flags, tools=True)
    timer = json.loads((root / 'ticks/trace.json').read_text())['meta']
    assert timer['done'] and timer['logs'] == ['Tick 1', 'Tick 2', 'Tick 3'], timer
    cli('app', 'counter', '--out', 'built', *flags, tools=True)
    app = root / 'built/counter'
    files = {p.relative_to(app).as_posix() for p in app.rglob('*') if p.is_file()}
    assert files == {'launcher.json', 'scripts/main.etapp'}, files
    image = app / 'scripts/main.etapp'
    report = inspect(app)
    assert report['sha256'] == digest(image) == inspect(image)['sha256']
    assert report['app']['id'] == 'counter' and report['abi'] == info['identity']['profile']['abi']
    host = run(['rustc', '--print', 'host-tuple'], root, build).strip()

    def export(entry, emit, out, *extra):
        cli('build', entry, '--mode', 'static', '--target', host, '--emit', emit,
            '--out', out, *extra, *flags, tools=True)
        caps = inspect(out)['capabilities']
        assert caps['target'] == host and caps['emit'] == emit
        return caps['requires'], caps['optional']

    services = export(entries['meter'], 'rust', 'meter-app')
    assert services == ({'meter.read': 3}, {'meter.mark': 2}), services
    room = export(entries['room'], 'staticlib', 'room-app', '--native-services')
    assert room == ({'room.note': 1, 'room.sample': 1}, {}), room
    contract = json.loads(cli('contract', entries['room'], '--against', 'room-app/contract.json'))
    assert inspect('room-app')['contract'] == contract
    run(['cc', '-std=c11', '-Iroom-app', 'room/.embedts-src/host.c',
         'room-app/libembedts_app.a', '-o', 'room-host'], root, build)
    cli('dev', entries['room'], '--input', 'room/.embedts-src/input.json',
        '--out', 'room-replay', *flags, tools=True)
    room_trace = json.loads((root / 'room-replay/trace.json').read_text())
    assert not room_trace['frames'] and room_trace['meta']['app_live_bytes'] == 0
    room_c = run([root / 'room-host'], root, empty).splitlines()
    rust_host = 'room/.embedts-src/rust'
    assert export(entries['room'], 'rust', f'{rust_host}/app', '--native-services') == room
    assert inspect(f'{rust_host}/app')['contract'] == contract
    room_rust = run(['cargo', 'run', '--manifest-path', f'{rust_host}/Cargo.toml', *flags],
                    root, build).splitlines()
    assert room_trace['meta']['logs'] == room_c == room_rust == ['warm']
    (root / 'sdk-hidden').rename(root / 'sdk')
    for emit, out in [('staticlib', 'c-app'), ('rust', 'examples/rust/app')]:
        policy = export('examples/headless/scripts/main.ts', emit, out,
                        '--launcher', 'examples/headless/launcher.json')
        assert policy == ({'input.button': 1}, {'output.feedback': 1})
    run(['cc', '-std=c11', '-Ic-app', 'examples/host.c', 'c-app/libembedts_app.a', '-o', 'c-host'], root, build)
    c = run([root / 'c-host'], root, empty).splitlines()
    assert re.fullmatch(r'cancel=100 peak=[1-9]\d* live=0', c[-1]), c
    rust = run(['cargo', 'run', '--manifest-path', 'examples/rust/Cargo.toml', *flags], root, build).strip()
    assert rust == c[0] == 'elapsed=25 pressed=true', rust
    return {'status': 'passed', 'binary': info['binary'], 'sha256': info['sha256'],
            'checksums_sha256': digest(root / 'SHA256SUMS'), 'templates': list(entries.values()),
            'init_check_inspect_path': 'empty', 'build_path': 'rust-and-host-linker', 'offline': True,
            'counter': labels, 'timer': timer['logs'], 'image': report,
            'meter': {'requires': services[0], 'optional': services[1]},
            'room': {'contract': contract, 'trace': room_trace['meta'], 'c': room_c, 'rust': room_rust},
            'static_host': host, 'c': c, 'rust': rust, 'device_executed': False}


def main():
    if not __debug__:
        raise RuntimeError('validation requires Python assertions')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--distribution', type=Path, required=True)
    parser.add_argument('--receipt', type=Path)
    args = parser.parse_args()
    env = {k: v for k, v in os.environ.items() if not k.startswith('EMBEDTS_')}
    with tempfile.TemporaryDirectory(prefix='embedts standalone ') as temp:
        root = shutil.copytree(args.distribution, Path(temp) / 'kit', symlinks=True)
        result = rehearse(root, env)
    text = json.dumps(result, indent=2) + '\n'
    if args.receipt:
        args.receipt.parent.mkdir(parents=True, exist_ok=True)
        args.receipt.write_text(text)
    print(text, end='')


if __name__ == '__main__':
    main()
