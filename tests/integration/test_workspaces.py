"""Exercise real SDK inputs and native compiler behavior across workspace boundaries."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SDK = ROOT / 'typescript/packages/sdk'


class Workspaces(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.compiler = Path(os.environ.get('EMBEDTS_TEST_COMPILER', ROOT / 'rust/target/debug/embedts')).resolve()
        if not cls.compiler.is_file():
            raise RuntimeError('Build embedts first or set EMBEDTS_TEST_COMPILER')

    def test_real_sdk_type_only_async_native_and_helpers(self):
        sources = [
            'import {sleep,nowMs} from "@dango/sdk/system";export async function main():Promise<number>{await sleep(1);return nowMs();}',
            'import {emit} from "@dango/sdk/native";export function main():number{emit(42);return 42;}',
            'import {Random} from "@dango/sdk/game";import {print} from "@dango/sdk/system";export function main():number{print("workspace");return new Random(1).int(0, 42);}',
        ]
        with tempfile.TemporaryDirectory(prefix='embedts-sdk-') as temporary:
            root = Path(temporary)
            for index, source in enumerate(sources):
                with self.subTest(index=index):
                    entry = root / f'main{index}.ts'
                    entry.write_text(source)
                    subprocess.run([self.compiler, 'check', entry, '--sdk', SDK], env={**os.environ, 'PATH': ''}, check=True, capture_output=True)

    def test_legacy_dango_imports_are_no_longer_resolved(self):
        with tempfile.TemporaryDirectory(prefix='embedts-legacy-import-') as temporary:
            entry = Path(temporary) / 'main.ts'
            for specifier, function in [('dango:host', 'emit'), ('dango:system', 'nowMs')]:
                with self.subTest(specifier=specifier):
                    entry.write_text(f'import {{ {function} }} from "{specifier}";export function main():number{{return 42;}}')
                    result = subprocess.run([self.compiler, 'check', entry, '--sdk', SDK], capture_output=True, text=True)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn(f"Cannot find module '{specifier}'", result.stderr)

    def test_copied_compiler_and_sdk_build_without_checkout_or_node(self):
        with tempfile.TemporaryDirectory(prefix='embedts-detached-') as temporary:
            root = Path(temporary)
            compiler = root / self.compiler.name
            shutil.copy2(self.compiler, compiler)
            sdk = root / '依赖 SDK'
            shutil.copytree(SDK, sdk, ignore=shutil.ignore_patterns('node_modules'))
            package = sdk / 'package.json'
            manifest = json.loads(package.read_text())
            manifest['embedts']['s31']['fixture_metadata'] = 'SDK-private'
            package.write_text(json.dumps(manifest))
            (root / 'sensor.ts').write_text('''
                import { readMotion, feedback, supports } from "@dango/sdk/device";
                import { request } from "@dango/sdk/native";
                export async function read(): Promise<number> {
                    if (await supports("hardware.feedback", 1)) await feedback();
                    const pin = (await request("hardware.button", "[3]")) as boolean;
                    const m = await readMotion(20);
                    return pin ? m.ax : m.ay;
                }
            ''')
            (root / 'main.ts').write_text('''
                import {read as sample} from "./sensor";
                import {cell} from "@dango/sdk/canvas";
                export async function main():Promise<number> {
                    const r = cell({x:0,y:0,width:100,height:100},2,1,0,0);
                    try { return await sample(); } catch { return r.width; }
                }
            ''')
            (root / 'launcher.json').write_text(json.dumps({
                'id': 'detached', 'entry': 'main.ts', 'requires': {'sensor.motion': 2},
                'optional': {'hardware.feedback': 1},
            }))
            (root / 'embedts.workspace.json').write_text(json.dumps({'sdk': sdk.name}))
            output = root / 'output'
            rust_bin = root / '.rust-only'
            rust_bin.mkdir()
            for tool in ('cargo', 'rustc', 'rustup'):
                path = shutil.which(tool)
                if path:
                    (rust_bin / tool).symlink_to(path)
            result = subprocess.run([compiler, 'app', '.', '--out', output], cwd=root,
                                    env={**os.environ, 'PATH': str(rust_bin)}, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = json.loads((output / 'build-report.json').read_text())
            identity = json.loads(subprocess.check_output([compiler, '--version']))
            self.assertEqual(report['toolchain'], identity)
            self.assertEqual(report['sdk']['version'], manifest['version'])
            self.assertEqual(report['sdk']['s31'], {
                'abi': identity['s31']['abi'],
                'capabilities': manifest['embedts']['s31']['capabilities'],
            })
            launcher = json.loads((output / 'detached/launcher.json').read_text())
            self.assertEqual(launcher['requires'], {'hardware.button': 1, 'sensor.motion': 2})
            self.assertEqual(launcher['optional'], {'hardware.feedback': 1})
            for field in ('requires', 'optional'):
                self.assertEqual(launcher[field], report['applications'][0][field])
            self.assertFalse((output / 'detached/sensor.ts').exists())
            self.assertFalse((output / 'detached/embedts.workspace.json').exists())


if __name__ == '__main__':
    unittest.main()
