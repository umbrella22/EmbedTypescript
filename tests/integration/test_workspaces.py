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
            'import {sleep,nowMs} from "dango:system";export async function main():Promise<number>{await sleep(1);return nowMs();}',
            'import {emit} from "dango:host";export function main():number{emit(42);return 42;}',
            'import {Random} from "@dango/sdk/game";import {print} from "@dango/sdk/system";export function main():number{print("workspace");return new Random(1).int(0, 42);}',
        ]
        with tempfile.TemporaryDirectory(prefix='embedts-sdk-') as temporary:
            root = Path(temporary)
            for index, source in enumerate(sources):
                with self.subTest(index=index):
                    entry = root / f'main{index}.ts'
                    entry.write_text(source)
                    subprocess.run([self.compiler, 'check', entry, '--sdk', SDK], env={**os.environ, 'PATH': ''}, check=True, capture_output=True)

    def test_copied_compiler_and_sdk_build_without_checkout_or_node(self):
        with tempfile.TemporaryDirectory(prefix='embedts-detached-') as temporary:
            root = Path(temporary)
            compiler = root / self.compiler.name
            shutil.copy2(self.compiler, compiler)
            sdk = root / '依赖 SDK'
            shutil.copytree(SDK, sdk, ignore=shutil.ignore_patterns('node_modules'))
            (root / 'main.ts').write_text('import {nowMs} from "@dango/sdk/system";export function main():number{return nowMs();}')
            (root / 'launcher.json').write_text('{"id":"detached","entry":"main.ts"}')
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
            self.assertEqual(report['sdk']['version'], json.loads((sdk / 'package.json').read_text())['version'])
            self.assertEqual(report['sdk']['s31']['abi'], identity['s31']['abi'])
            self.assertFalse((output / 'detached/embedts.workspace.json').exists())


if __name__ == '__main__':
    unittest.main()
