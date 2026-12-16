#!/usr/bin/env python3
"""Pack and verify the standalone npm SDK with a matching native EmbedTS CLI."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

from package_toolchain import sdk_files

ROOT = Path(__file__).resolve().parents[1]
SDK = ROOT / 'packages/sdk'
NAME = '@embed-typescript/sdk'


def stage_package(stage, compiler):
    sdk = json.loads((SDK / 'package.json').read_bytes())
    pin = json.loads((ROOT / 'embedts-toolchain.json').read_bytes())
    identity = json.loads(subprocess.check_output([compiler, '--version']))
    if not (sdk['name'] == '@embedts/sdk' and sdk['private'] is True
            and sdk['version'] == pin['version'] == identity['version']
            and sdk['embedts']['contract']['abi'] == pin['profile']['abi'] == 4
            and identity['profile'] == pin['profile'] and identity['name'] == 'embedts'):
        raise ValueError('expected matching EmbedTS compiler, toolchain pin and ABI 4 SDK')

    # The shipped CLI copies package.json, LICENSE and src/ from its --sdk path.
    # Its templates use the original manifest name, not the npm install name.
    for relative in sdk_files(SDK):
        dest = stage / 'abi4' / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(SDK / relative, dest)
    shutil.copyfile(SDK / 'LICENSE', stage / 'LICENSE')
    readme = (SDK / 'npm/README.md').read_text()
    (stage / 'README.md').write_text(readme.replace('VERSION', sdk['version']))
    manifest = {
        'name': NAME,
        'version': sdk['version'],
        'description': 'TypeScript and TSX SDK for native embedded apps built with EmbedTS',
        'license': sdk['license'],
        'repository': {'type': 'git', 'url': 'git+https://github.com/umbrella22/EmbedTypescript.git',
                       'directory': 'packages/sdk'},
        'type': sdk['type'],
        'exports': {key: f'./abi4/{Path(value).as_posix()}' for key, value in sdk['exports'].items()},
        'embedts': {'contract': sdk['embedts']['contract'], 'sources': './abi4/src'},
        'publishConfig': {'access': 'public'},
    }
    (stage / 'package.json').write_text(json.dumps(manifest, indent=2) + '\n')
    return manifest


def test_install(project, archive, compiler, stage):
    project.mkdir()
    (project / 'package.json').write_text('{"private":true}\n')
    subprocess.run(['npm', 'install', '--ignore-scripts', '--offline', '--no-save',
                    '--no-audit', '--no-fund', archive], cwd=project, check=True)
    installed = project / 'node_modules' / NAME
    for file in stage.rglob('*'):
        if file.is_file() and file.read_bytes() != (installed / file.relative_to(stage)).read_bytes():
            raise ValueError(f'installed file differs: {file.name}')

    def run(*args):
        subprocess.run([compiler, *args], cwd=project, check=True)

    for template, suffix in [('counter', 'tsx'), ('headless', 'ts'), ('extension', 'ts')]:
        run('init', template, '--template', template, '--sdk', installed / 'abi4')
        run('check', f'{template}/scripts/main.{suffix}')

    # Also exercise the public scope with TSX and a library containing relative imports.
    (project / 'embedts.workspace.json').write_text(json.dumps({'sdk': f'node_modules/{NAME}'}))
    source = (project / 'counter/scripts/main.tsx').read_text().replace('@embedts/sdk', NAME)
    (project / 'app.tsx').write_text(source)
    run('check', 'app.tsx')
    (project / 'grid.ts').write_text('''
import { cell } from "@embed-typescript/sdk/canvas";
export async function main(): Promise<number> {
  return cell({ x: 0, y: 0, width: 20, height: 10 }, 2, 1, 0, 0).width;
}
''')
    run('check', 'grid.ts')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True, help='new output directory')
    args = parser.parse_args()
    compiler = args.compiler.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='embedts-npm-') as directory:
        root = Path(directory)
        stage = root / 'package'
        manifest = stage_package(stage, compiler)
        result, = json.loads(subprocess.check_output(
            ['npm', 'pack', '--ignore-scripts', '--json', '--pack-destination', root], cwd=stage))
        files = sorted(p.relative_to(stage).as_posix() for p in stage.rglob('*') if p.is_file())
        if (sorted(f['path'] for f in result['files']) != files or result['name'] != NAME
                or result['version'] != manifest['version']):
            raise ValueError('unexpected npm package contents')
        archive = root / result['filename']
        test_install(root / 'consumer', archive, compiler, stage)
        args.out.mkdir(parents=True)
        shutil.copyfile(archive, args.out / archive.name)
        print(archive.name, result['integrity'])


if __name__ == '__main__':
    main()
