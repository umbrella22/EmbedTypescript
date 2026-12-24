"""Run chained computed functions through a standalone CLI and source SDK."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class CallableComputed(unittest.TestCase):
    def test_call_through_imports_and_legacy_reads(self):
        with tempfile.TemporaryDirectory(prefix='embedts-computed-') as tmp:
            work = Path(tmp)
            compiler = Path(os.environ.get('EMBEDTS_TEST_COMPILER', ROOT / 'target/debug/embedts'))
            cli = shutil.copy2(compiler, work / 'embedts')
            shutil.copytree(ROOT / 'packages/sdk', work / 'sdk',
                            ignore=shutil.ignore_patterns('node_modules'))
            (work / 'meter.ts').write_text("""
                import { reactive, computed as derive } from "@embedts/sdk/view";
                export const meter = reactive({ raw: 237, enabled: true });
                function format(n: number) {
                  return `${n < 10 ? "0" : ""}${n} C`;
                }
                const degrees = derive(() => Math.floor(meter.raw / 10));
                export const caption = derive(() => format(degrees()));
                export const label = derive(() => {
                  if (meter.enabled) return caption();
                  return "--";
                });
            """)
            (work / 'main.ts').write_text("""
                import { computed, signal } from "@embedts/sdk/view";
                import { print } from "@embedts/sdk/system";
                import { meter, label as text, caption } from "./meter";
                export function main() {
                  const suffix = signal("!");
                  const title = computed(() => text() + suffix.get());
                  const first = title();
                  meter.raw = 239;
                  print(title());
                  meter.enabled = false;
                  meter.raw = 241;
                  print(`${title()} / ${caption.get()}`);
                  suffix.set("?");
                  meter.enabled = true;
                  print(`${title.get()} / ${first}`);
                  meter.raw = 70;
                  print(title());
                  let reads = 0;
                  const probe = computed(() => ++reads);
                  print(`${probe.get()} ${probe.get()}`);
                }
            """)
            result = subprocess.run([cli, 'dev', 'main.ts', '--out', 'preview', '--sdk', 'sdk',
                                     '--locked', '--offline'], cwd=work, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            meta = json.loads((work / 'preview/trace.json').read_text())['meta']
            self.assertEqual(meta['logs'], ['23 C!', '--! / 24 C', '24 C? / 23 C!', '07 C?', '1 2'])
            self.assertTrue(meta['done'])
            self.assertEqual(meta['app_live_bytes'], 0)
