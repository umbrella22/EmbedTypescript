"""Link real static outputs from an isolated project without using a JS runtime."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
HOSTS = ROOT / 'tests/integration/static'


class StaticDelivery(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.compiler = Path(os.environ.get('EMBEDTS_TEST_COMPILER', ROOT / 'target/debug/embedts')).resolve()
        cls.triple = subprocess.check_output(['rustc', '--print', 'host-tuple'], text=True).strip()

    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix='embedts-static-')
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.cli = shutil.copy2(self.compiler, self.root / 'embedts')
        shutil.copytree(ROOT / 'packages/sdk', self.root / 'sdk',
                        ignore=shutil.ignore_patterns('node_modules'))
        shutil.copytree(ROOT / 'examples/headless', self.root / 'source',
                        ignore=shutil.ignore_patterns('node_modules', 'dist'))
        self.source = 'source/scripts/main.ts'

    def build(self, *args, failure=None):
        result = subprocess.run([self.cli, 'build', self.source, '--sdk', 'sdk', *args],
                                cwd=self.root, capture_output=True, text=True)
        if failure is None:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(failure, result.stderr)

    def export(self, kind, out):
        self.build('--mode', 'static', '--emit', kind, '--target', self.triple,
                   '--launcher', 'source/launcher.json', '--offline', '--locked', '--out', out)
        bundle = self.root / out
        cap = json.loads((bundle / 'capabilities.json').read_text())
        self.assertEqual(cap['target'], self.triple)
        self.assertEqual(cap['requires'], {'input.button': 1})
        self.assertEqual(cap['optional'], {'output.feedback': 1})
        self.assertEqual(cap['core'], ['clock', 'log', 'sleep', 'supports'])
        self.assertEqual(cap['c_abi'], 1 if kind == 'staticlib' else None)
        memory = json.loads((bundle / 'memory.json').read_text())
        self.assertTrue(memory['heap_required'])
        self.assertIsNone(memory['peak_stack_bytes'])
        self.assertGreater(memory['prelink_section_bytes']['text'], 0)
        return bundle, memory

    def test_dense_indexing_links_and_runs_in_a_c_only_host(self):
        shutil.copyfile(ROOT / 'tests/integration/headless/telemetry.ts', self.root / self.source)
        self.build('--mode', 'static', '--emit', 'staticlib', '--target', self.triple,
                   '--locked', '--offline', '--out', 'app')
        probe = ROOT / 'tests/integration/benchmarks/headless/telemetry.c'
        subprocess.run(['cc', '-std=c11', '-Wall', '-Wextra', '-Werror', '-O2', '-Iapp',
                        probe, 'app/libembedts_app.a', '-lm', '-o', 'probe'], cwd=self.root, check=True)
        line = subprocess.check_output([self.root / 'probe'], cwd=self.root, text=True)
        self.assertRegex(line, r'desktop runs=1001 heap_peak=[1-9]\d* live=0 ns_p50=')

    def test_c_lifecycle_and_dynamic_service_policy_match(self):
        app, memory = self.export('staticlib', 'native app')
        lib = app / 'libembedts_app.a'
        self.assertEqual(memory['archive_bytes'], lib.stat().st_size)
        subprocess.run(['cc', '-std=c11', '-Wall', '-Wextra', '-Werror', '-O2', '-I', app,
                        HOSTS / 'host.c', lib, '-o', 'probe'], cwd=self.root, check=True)
        lines = subprocess.check_output([self.root / 'probe'], text=True).splitlines()
        self.assertEqual(lines[:3], ['elapsed=25 pressed=true'] * 2 + ['elapsed=25 pressed=false'])
        self.assertRegex(lines[3], r'^cancel=100 peak=[1-9]\d* live=0$')
        subprocess.run([self.cli, 'app', 'source', '--out', 'dynamic', '--sdk', 'sdk',
                        '--locked', '--offline'], cwd=self.root, check=True)
        launcher = json.loads((self.root / 'dynamic/ts-headless/launcher.json').read_text())
        caps = json.loads((app / 'capabilities.json').read_text())
        for field in ['requires', 'optional']:
            self.assertEqual(caps[field], launcher[field])

    def test_zero_delay_yields_and_only_used_callbacks_are_required(self):
        (self.root / self.source).write_text('''
            import {sleep} from "@embedts/sdk/system";
            export async function main():Promise<void> { await sleep(0); await sleep(5); }
        ''')
        self.build('--mode', 'static', '--emit', 'staticlib', '--target', self.triple, '--offline')
        bundle = self.root / 'embedts-static'
        cap = json.loads((bundle / 'capabilities.json').read_text())
        self.assertEqual(cap['core'], ['clock', 'sleep'])
        self.assertEqual(cap['requires'], {})
        (self.root / 'timer.c').write_text('''
            #include "embedts_app.h"
            #include <stdlib.h>
            #include <assert.h>
            static uint64_t now(void *p) { return *(uint64_t *)p; }
            void *embedts_alloc(size_t n, size_t a) {
                assert(a <= _Alignof(max_align_t)); return malloc(n);
            }
            void embedts_free(void *p, size_t n, size_t a) { free(p); }
            void embedts_abort(void) { abort(); }
            int main(void) {
                uint64_t clock = 0;
                uint32_t delay = 99;
                embedts_host h = {.abi = EMBEDTS_APP_ABI, .size = sizeof h,
                                  .context = &clock, .now_ms = now};
                assert(embedts_app_start(&h, &delay) == EMBEDTS_PENDING && delay == 0);
                assert(embedts_app_poll(&delay) == EMBEDTS_PENDING && delay == 5);
                clock = 8;
                assert(embedts_app_poll(&delay) == EMBEDTS_COMPLETE);
                assert(embedts_app_stop() == EMBEDTS_COMPLETE);
            }
        ''')
        subprocess.run(['cc', '-std=c11', '-I', bundle, 'timer.c', bundle / 'libembedts_app.a',
                        '-o', 'timer'], cwd=self.root, check=True)
        subprocess.run([self.root / 'timer'], check=True)

    def test_standalone_rust_host(self):
        project = self.root / 'host'
        shutil.copytree(HOSTS / 'rust', project, ignore=shutil.ignore_patterns('app', 'target'))
        bundle, _ = self.export('rust', 'host/app')
        self.assertFalse((bundle / 'src/ffi.rs').exists())
        log = subprocess.check_output(['cargo', 'run', '--quiet', '--offline', '--locked'],
                                      cwd=project, text=True)
        self.assertEqual(log, 'elapsed=25 pressed=true\n')

    def test_headless_meter_with_custom_services(self):
        source = self.root / 'source/water-meter'
        shutil.copytree(ROOT / 'examples/water-meter', source,
                        ignore=shutil.ignore_patterns('node_modules', 'dist'))
        self.source = 'source/water-meter/main.ts'
        args = ['--mode', 'static', '--target', self.triple, '--locked', '--offline']
        self.build(*args, '--emit', 'staticlib', '--out', 'unsupported',
                   failure='C ABI v1 has no JSON channel')
        self.assertFalse((self.root / 'unsupported').exists())

        project = self.root / 'host'
        shutil.copytree(HOSTS / 'rust', project, ignore=shutil.ignore_patterns('app', 'target'))
        shutil.copyfile(source / 'host.rs', project / 'src/main.rs')
        self.build(*args, '--emit', 'rust', '--out', 'host/app')
        cap = json.loads((project / 'app/capabilities.json').read_text())
        self.assertEqual(cap['core'], ['json', 'log'])
        self.assertEqual(cap['requires'], {'water.read': 1, 'water.enqueue': 1})
        self.assertEqual(cap['optional'], {})
        self.assertIsNone(cap['c_abi'])
        tree = subprocess.check_output(['cargo', 'tree', '--offline', '--locked', '--prefix', 'none'],
                                       cwd=project, text=True)
        packages = [line.split()[0] for line in tree.splitlines()]
        self.assertIn('embedts-app', packages)
        self.assertNotRegex(' '.join(packages).lower(), 'lvgl|embedts-ui')
        log = subprocess.check_output(['cargo', 'run', '--quiet', '--offline', '--locked'],
                                      cwd=project, text=True)
        self.assertEqual(log.splitlines(), ['queued 12 L', 'retry next wake', 'queued 8 L'])

    def test_rejects_wrong_targets_conflicting_policy_and_unsupported_calls(self):
        out = self.root / 'bad'
        args = ['--mode', 'static', '--emit', 'staticlib', '--out', out, '--target']
        for triple in ['s31', '../../target-escape', 'custom-target.json']:
            self.build(*args, triple, failure='Rust target triple')
        self.build('--mode', 'typo', failure='unknown mode')
        self.build('--mode', 'static', '--target', self.triple, '--emit', 'etapp', failure='--emit')
        self.build('--target', self.triple, '--out', out, failure='unknown app target')
        args.extend([self.triple, '--launcher', 'source/launcher.json'])
        launcher = self.root / 'source/launcher.json'
        workspace = self.root / 'source/embedts.workspace.json'
        workspace.write_text('{"profile":"s31"}')
        self.build(*args, failure='profile mismatch')
        workspace.unlink()
        launcher.write_text('{"entry":"wrong.ts"}')
        self.build(*args, failure='match the input')
        launcher.write_text('{"entry":"scripts/main.ts","requires":{"input.button":2}}')
        self.build(*args, failure='input.button v2')
        launcher.write_text('{"entry":"scripts/main.ts"}')
        (self.root / self.source).write_text('''
            import {readBattery} from "@embedts/sdk/device";
            export async function main():Promise<void> { await readBattery(); }
        ''')
        self.build(*args, failure='power.battery')
        self.assertFalse(out.exists())
        out.mkdir()
        (out / 'keep').write_text('previous bundle')
        self.build(*args, failure='output already exists')
        self.assertEqual((out / 'keep').read_text(), 'previous bundle')
