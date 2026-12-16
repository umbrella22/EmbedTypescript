"""Exercise real SDK inputs and native compiler behavior across workspace boundaries."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SDK = ROOT / 'packages/sdk'


class Workspaces(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.compiler = Path(os.environ.get('EMBEDTS_TEST_COMPILER', ROOT / 'target/debug/embedts')).resolve()
        if not cls.compiler.is_file():
            raise RuntimeError('Build embedts first or set EMBEDTS_TEST_COMPILER')

    def test_checkout_supports_init_and_static_export_without_sdk_flags(self):
        with tempfile.TemporaryDirectory(prefix='embedts-layout-') as temporary:
            root = Path(temporary)
            project = root / 'counter'
            subprocess.run([self.compiler, 'init', project], cwd=ROOT, check=True, capture_output=True)
            self.assertEqual((project / '.embedts-src/sdk/package.json').read_bytes(),
                             (SDK / 'package.json').read_bytes())
            # A dynamic profile in the shared workspace would reject this example.
            host = subprocess.check_output(['rustc', '--print', 'host-tuple'], text=True).strip()
            subprocess.run([self.compiler, 'build', 'examples/headless/scripts/main.ts',
                            '--mode', 'static', '--emit', 'rust', '--target', host,
                            '--launcher', 'examples/headless/launcher.json', '--offline',
                            '--locked', '--out', root / 'native'], cwd=ROOT, check=True)
            self.assertTrue((root / 'native/src/app.rs').is_file())

    def test_real_sdk_type_only_async_native_and_helpers(self):
        sources = [
            'import {sleep,nowMs} from "@embedts/sdk/system";export async function main():Promise<number>{await sleep(1);return nowMs();}',
            'import {emit} from "@embedts/sdk/native";export function main():number{emit(42);return 42;}',
            'import {Random} from "@embedts/sdk/game";import {print} from "@embedts/sdk/system";export function main():number{print("workspace");return new Random(1).int(0, 42);}',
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
            for specifier, function in [('dango:host', 'emit'), ('dango:system', 'nowMs'),
                                        ('@dango/sdk/system', 'nowMs')]:
                with self.subTest(specifier=specifier):
                    entry.write_text(f'import {{ {function} }} from "{specifier}";export function main():number{{return 42;}}')
                    result = subprocess.run([self.compiler, 'check', entry, '--sdk', SDK], capture_output=True, text=True)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn(f"Cannot find module '{specifier}'", result.stderr)

    def test_device_commands_cannot_use_the_json_transport(self):
        with tempfile.TemporaryDirectory(prefix='embedts-device-') as temporary:
            entry = Path(temporary) / 'main.ts'
            for operation in ('hardware.button', 'input.button', 'output.tone', 'power.battery'):
                with self.subTest(operation=operation):
                    entry.write_text('import {request} from "@embedts/sdk/native";'
                                     'export async function main():Promise<number>{'
                                     f'return (await request("{operation}", "[]")) as number;}}')
                    result = subprocess.run([self.compiler, 'check', entry, '--sdk', SDK],
                                            capture_output=True, text=True)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn('use the typed device operation', result.stderr)

    def test_copied_compiler_and_sdk_build_without_checkout_or_node(self):
        with tempfile.TemporaryDirectory(prefix='embedts-detached-') as temporary:
            root = Path(temporary)
            compiler = root / self.compiler.name
            shutil.copy2(self.compiler, compiler)
            sdk = root / '依赖 SDK'
            shutil.copytree(SDK, sdk, ignore=shutil.ignore_patterns('node_modules'))
            package = sdk / 'package.json'
            manifest = json.loads(package.read_text())
            manifest['embedts']['contract']['fixture_metadata'] = 'SDK-private'
            package.write_text(json.dumps(manifest))
            (root / 'sensor.ts').write_text('''
                import { readMotion, feedback, supports, buttonPressed } from "@embedts/sdk/device";
                export async function read(): Promise<number> {
                    if (await supports("output.feedback", 1)) await feedback();
                    const pin = await buttonPressed(3);
                    const m = await readMotion(20);
                    return pin ? m.ax : m.ay;
                }
            ''')
            for extra in ['Orphan.tsx', 'helper.mts', 'old.cts', 'private.TSX', 'helper.d.ts']:
                (root / extra).write_text('export const privateAsset = 123;')
            (root / 'main.ts').write_text('''
                import {read as sample} from "./sensor";
                import {cell} from "@embedts/sdk/canvas";
                export async function main():Promise<number> {
                    const r = cell({x:0,y:0,width:100,height:100},2,1,0,0);
                    try { return await sample(); } catch { return r.width; }
                }
            ''')
            (root / 'launcher.json').write_text(json.dumps({
                'id': 'detached', 'entry': 'main.ts', 'requires': {'sensor.motion': 2},
                'optional': {'output.feedback': 1},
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
            self.assertEqual(report['sdk']['contract'], {
                'abi': identity['profile']['abi'],
                'capabilities': manifest['embedts']['contract']['capabilities'],
            })
            launcher = json.loads((output / 'detached/launcher.json').read_text())
            self.assertEqual(launcher['requires'], {'input.button': 1, 'sensor.motion': 2})
            self.assertEqual(launcher['optional'], {'output.feedback': 1})
            for field in ('requires', 'optional'):
                self.assertEqual(launcher[field], report['applications'][0][field])
            self.assertFalse([path for path in (output / 'detached').rglob('*')
                              if path.suffix.lower() in ('.ts', '.tsx', '.mts', '.cts')])
            self.assertFalse((output / 'detached/embedts.workspace.json').exists())
            self.assertFalse((output / 'detached' / sdk.name).exists())


if __name__ == '__main__':
    unittest.main()
