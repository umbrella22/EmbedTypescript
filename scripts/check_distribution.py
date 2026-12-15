#!/usr/bin/env python3
"""Install and exercise the packaged toolchain from a detached project."""
import argparse
import hashlib
import json
import os
import shutil
from pathlib import Path
import struct
import subprocess
import tempfile


def run(args, cwd, env):
    result = subprocess.run(list(map(str, args)), cwd=cwd, env=env, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError(f'{args[0]} failed ({result.returncode}):\n{result.stdout}{result.stderr}')
    return result.stdout


def build_environments(root, env):
    rust_bin = root / 'rust-bin'
    rust_bin.mkdir()
    for tool in ('cargo', 'rustc', 'rustup'):
        path = shutil.which(tool, path=env['PATH'])
        if path:
            (rust_bin / tool).symlink_to(path)
    rust_path = {**env, 'PATH': str(rust_bin)}
    # Cold Cargo builds can link host build.rs programs. Supply a native host
    # linker, but no JS, Python or cross-C tools. Then repeat on Rust-only PATH.
    link_bin = root / 'host-linker'
    link_bin.mkdir()
    for tool in ('cc', 'as', 'ld'):
        path = shutil.which(tool, path=env['PATH'])
        if path:
            (link_bin / tool).symlink_to(path)
    cold_path = {**env, 'PATH': os.pathsep.join([str(rust_bin), str(link_bin)])}
    return rust_path, cold_path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--distribution', type=Path, required=True)
    parser.add_argument('--packages', type=Path, required=True)
    parser.add_argument('--receipt', type=Path)
    args = parser.parse_args()
    manifests = list(args.distribution.resolve().glob('*.json'))
    if len(manifests) != 1:
        raise ValueError('distribution must contain exactly one toolchain manifest')
    package_root = args.packages.resolve()
    packages = []
    for pattern in ('embedts-builder-*.tgz', 'embedts-sdk-*.tgz'):
        found = list(package_root.glob(pattern))
        if len(found) != 1:
            raise ValueError(f'expected exactly one {pattern} package')
        packages.extend(found)
    env = dict(os.environ)
    for key in ('EMBEDTS_BIN', 'EMBEDTS_TEST_COMPILER'):
        env.pop(key, None)
    with tempfile.TemporaryDirectory(prefix='embedts-distribution-') as temporary:
        root = Path(temporary)
        project = root / 'project with spaces'
        project.mkdir()
        (project / 'package.json').write_text('{"name":"detached-consumer","private":true,"type":"module"}')
        run(['npm', 'install', '--offline', '--ignore-scripts', '--no-audit', '--no-fund', *packages], project, env)
        node = run(['node', '-p', 'process.execPath'], project, env).strip()
        toolchain = project / 'node_modules/@embedts/builder/bin/toolchain.mjs'
        launcher = project / 'node_modules/@embedts/builder/bin/embedts.mjs'
        run([node, toolchain, 'install', manifests[0]], project, env)
        (project / 'embedts.workspace.json').write_text('{"sdk":"node_modules/@embedts/sdk"}')
        (project / 'launcher.json').write_text('{"id":"distribution-check","entry":"main.tsx"}')
        (project / 'touch.ts').write_text('''
            import {readTouch} from "@embedts/sdk/device";
            export async function taps():Promise<number> {
                const touch = await readTouch(0);
                return touch.releases;
            }
        ''')
        (project / 'Panel.tsx').write_text('''
            export function Panel(p: { title: string }) {
                return <view><label key="title" text={p.title} x={0} y={1} width={60} height={20}/></view>;
            }
        ''')
        (project / 'main.tsx').write_text('''
            import {nowMs} from "@embedts/sdk/system";
            import {Random} from "@embedts/sdk/game";
            import {Panel} from "./Panel";
            import {taps} from "./touch";
            export async function main():Promise<number> {
                const ui = <Panel title="Hello" />;
                return ui.length + nowMs() + new Random(1).int(0, 42) + await taps();
            }
        ''')
        native = run([node, toolchain, 'path'], project, env).strip()
        empty_path = {**env, 'PATH': ''}
        # Use the native CLI, not the wrapper, with no interpreters on PATH.
        starter = root / 'standalone starter'
        run([native, 'init', starter, '--id', 'first-app'], project, empty_path)
        run([native, 'check', 'scripts/main.tsx'], starter, empty_path)
        run([node, launcher, 'check', 'main.tsx'], project, empty_path)
        run([native, 'check', 'main.tsx'], project, empty_path)
        rust_path, cold_path = build_environments(root, env)
        (project / 'timer.ts').write_text('''
            import {sleep, print} from "@embedts/sdk/system";
            export async function main():Promise<void> { await sleep(10); print("ready"); }
        ''')
        triple = json.loads(run([native, '--version'], project, empty_path))['profile']['rust_target']
        bundle = root / 'static'
        static = [native, 'build', 'timer.ts', '--mode', 'static', '--target', triple,
                  '--emit', 'staticlib', '--locked', '--out']
        run([*static, root / 'initial'], project, cold_path)
        run([*static, bundle, '--offline'], project, rust_path)
        capabilities = json.loads((bundle / 'capabilities.json').read_text())
        assert json.loads(run([native, 'inspect', bundle], project, empty_path))['capabilities'] == capabilities
        assert capabilities['target'] == triple and capabilities['c_abi'] == 1
        assert capabilities['core'] == ['clock', 'log', 'sleep'] and capabilities['requires'] == {}
        archive = (bundle / 'libembedts_app.a').read_bytes()
        assert archive == (root / 'initial/libembedts_app.a').read_bytes()
        assert archive.startswith(b'!<arch>\n') and (bundle / 'embedts_app.h').is_file()
        assert json.loads((bundle / 'memory.json').read_text())['archive_bytes'] == len(archive)
        # Each backend has its own Cargo cache. A fresh dynamic cache also
        # links build scripts before we can exercise its Rust-only fast path.
        initial = root / 'dynamic-initial'
        run([native, 'app', '.', '--out', initial], project, cold_path)
        wrapped_output, native_output = root / 'wrapped', root / 'native'
        run([node, launcher, 'app', '.', '--offline', '--out', wrapped_output], project, rust_path)
        run([native, 'app', '.', '--offline', '--out', native_output], project, rust_path)
        report = json.loads((native_output / 'build-report.json').read_text())
        wrapper_report = json.loads((wrapped_output / 'build-report.json').read_text())
        assert report['toolchain'] == wrapper_report['toolchain']
        identity = json.loads(run([native, '--version'], project, empty_path))
        assert report['toolchain'] == identity
        sdk = json.loads((project / 'node_modules/@embedts/sdk/package.json').read_text())
        assert report['sdk']['version'] == sdk['version']
        assert report['applications'][0]['requires'] == {'input.wait': 1}
        payload = native_output / 'distribution-check/main.etapp'
        data = payload.read_bytes()
        assert data == (initial / 'distribution-check/main.etapp').read_bytes()
        assert data == (wrapped_output / 'distribution-check/main.etapp').read_bytes()
        inspected = json.loads(run([native, 'inspect', payload.parent], project, empty_path))
        assert inspected['sha256'] == hashlib.sha256(data).hexdigest()
        assert inspected['app']['requires'] == {'input.wait': 1}
        assert data[:8] == b'DGTSAOT\0'
        abi, entry, initialized, memory, text_start, text_end, relocations = struct.unpack_from('<7I', data, 8)
        assert abi == identity['profile']['abi'] == report['sdk']['contract']['abi']
        assert 0 <= text_start <= entry < text_end <= initialized <= memory
        assert len(data) == 36 + initialized + relocations * 4
        assert report['applications'][0]['sha256'] == hashlib.sha256(data).hexdigest()
        for excluded in ('package.json', 'package-lock.json', 'embedts.workspace.json', 'embedts-toolchain.json', '.embedts', 'node_modules', 'main.tsx', 'Panel.tsx', 'touch.ts', 'timer.ts'):
            assert not (native_output / 'distribution-check' / excluded).exists(), excluded
        receipt = {'status': 'passed', 'toolchain': identity, 'sdk': report['sdk'],
                   'platform': json.loads(manifests[0].read_text())['platform'],
                   'arch': json.loads(manifests[0].read_text())['arch'],
                   'package_sha256': {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in packages},
                   'static_archive_sha256': hashlib.sha256(archive).hexdigest(),
                   'payload_sha256': hashlib.sha256(data).hexdigest(),
                   'wrapper_and_native_match': True, 'native_environment': {'check_path': 'empty', 'build_path': 'rust-only',
                   'initial_path': 'rust-and-host-linker', 'static_offline_path': 'rust-only'},
                   'device_executed': False}
    text = json.dumps(receipt, indent=2) + '\n'
    if args.receipt:
        args.receipt.parent.mkdir(parents=True, exist_ok=True)
        args.receipt.write_text(text)
    print(text, end='')


if __name__ == '__main__':
    main()
