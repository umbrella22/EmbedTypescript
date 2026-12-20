"""Exercise the shipped native command, not a second TS implementation."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
UI = ROOT / 'tests/integration/ui-host'


class DesktopPreview(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix='embedts-preview-')
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        compiler = Path(os.environ.get('EMBEDTS_TEST_COMPILER', ROOT / 'target/debug/embedts'))
        self.cli = shutil.copy2(compiler, self.root / 'embedts')
        shutil.copytree(ROOT / 'packages/sdk', self.root / 'sdk',
                        ignore=shutil.ignore_patterns('node_modules'))

    def dev(self, entry, output, fixture=None, steps=256, failure=None):
        (self.root / 'input.json').write_text(json.dumps(fixture or {}))
        result = subprocess.run([self.cli, 'dev', entry, '--out', output, '--sdk', 'sdk',
                                 '--steps', str(steps), '--input', 'input.json', '--locked', '--offline'],
                                cwd=self.root, capture_output=True, text=True)
        if failure:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(failure, result.stderr)
            return
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads((self.root / output / 'trace.json').read_text())

    def test_headless_language_example_and_telemetry_outside_the_workspace(self):
        guide = (ROOT / 'docs/guides/typescript.md').read_text()
        (self.root / 'sample.ts').write_text(guide.split('```ts\n', 1)[1].split('```', 1)[0])
        data = self.dev('sample.ts', 'sample')
        self.assertEqual(data['meta']['logs'], ['sample 0', 'sample -1', 'sample 6'])
        source = self.root / 'telemetry.ts'
        shutil.copy2(ROOT / 'tests/integration/headless/telemetry.ts', source)
        reference = subprocess.run(['node', UI / 'reference.mjs', source.as_uri()],
                                   cwd=self.root, capture_output=True, text=True, check=True)
        data = self.dev(source.name, 'replay')
        self.assertEqual(data['meta']['logs'], reference.stdout.splitlines())
        self.assertEqual(data['meta']['app_live_bytes'], 0)
        self.assertTrue(data['meta']['done'])
        self.assertEqual(data['frames'], [])
        image = self.root / 'telemetry.etapp'
        subprocess.run([self.cli, 'build', source.name, '--target', 's31', '--sdk', 'sdk',
                        '--out', image, '--offline', '--locked'], cwd=self.root, check=True)
        info = json.loads(subprocess.check_output([self.cli, 'inspect', image], cwd=self.root))
        self.assertEqual((info['target'], info['abi']), ('s31', 4))
        self.assertEqual(info['image_bytes'], image.stat().st_size)

    def test_language_guide_presence_and_window(self):
        guide = (ROOT / 'docs/guides/typescript.md').read_text()
        patch, window = [part.split('```', 1)[0] for part in guide.split('```ts\n')[2:4]]
        (self.root / 'window.ts').write_text('import { print } from "@embedts/sdk/system";\n' + patch + """
            export function main(): void {
              print(apply({}));
              print(apply({x: undefined}));
              print(apply({x: null}));
              print(apply({x: 0}));
        """ + window + """
              print(`${counts.get("samples")!} ${JSON.stringify(history)} ${cursor}`);
            }
        """)
        data = self.dev('window.ts', 'window')
        *rows, last = data['meta']['logs']
        self.assertEqual([json.loads(row) for row in rows], [
            dict(sent=False, x=7, shown=7), dict(sent=True, x=5, shown=5),
            dict(sent=True, x=None, shown=-1), dict(sent=True, x=0, shown=0)])
        self.assertEqual(last, '5 [8,3,0,5] 1')

    def test_headless_tape_is_ordered_versioned_and_excludes_payloads(self):
        meter = ROOT / 'examples/water-meter'
        source = meter / 'main.ts'
        fixture = json.loads((meter / 'input.json').read_text())
        data = self.dev(source, 'meter', fixture)
        self.assertEqual(data['frames'], [])
        meta = data['meta']
        self.assertEqual(meta['logs'], ['queued 12 L'])
        self.assertEqual(meta['app_live_bytes'], 0)
        self.assertEqual(meta['unused_services'], 0)
        self.assertEqual(meta['services'], [
            dict(name='water.read', version=1, ms=0, status='ok'),
            dict(name='water.enqueue', version=1, ms=0, status='ok')])
        read, enqueue = fixture['services']
        for index, (steps, reason) in enumerate([
            ([dict(read, version=2)], 'wrong version'),
            ([dict(read, name='unknown')], 'undeclared service'),
            ([dict(read, error='extra')], 'invalid service fixture'),
            ([enqueue, read], 'order or arguments differ'),
            ([read, dict(enqueue, args=[1000, 1012, 11])], 'differ at index 1'),
            ([read, enqueue, read], 'unused service responses'),
        ]):
            out = f'bad-{index}'
            self.dev(source, out, {'services': steps}, failure=reason)
            self.assertFalse((self.root / out).exists())
        self.dev(source, 'missing', failure='service order or arguments differ')

    def test_headless_scripted_failure_is_catchable_but_mismatch_is_fatal(self):
        shutil.copytree(ROOT / 'examples/water-meter/port', self.root / 'port')
        (self.root / 'embedts.workspace.json').write_text('{"packages":["port"]}')
        (self.root / 'read.ts').write_text('''
            import { read } from "@example/water/meter";
            import { print, sleep } from "@embedts/sdk/system";
            export async function main():Promise<void>{
              await sleep(25);
              try { await read(); } catch { print("retry"); }
            }
        ''')
        error = dict(name='water.read', version=1, args=[], error='private host detail')
        data = self.dev('read.ts', 'read', {'services':[error]})
        self.assertEqual(data['meta']['logs'], ['retry'])
        self.assertNotIn('private host detail', json.dumps(data))
        self.assertEqual(data['meta']['services'][0]['status'], 'error')
        self.assertEqual(data['meta']['services'][0]['ms'], 25)
        self.dev('read.ts', 'bad', {'services':[dict(error, args=[1])]},
                 failure='service order or arguments differ')

    def test_service_result_respects_tape_and_message_boundary(self):
        shutil.copytree(ROOT / 'examples/water-meter/port', self.root / 'port')
        (self.root / 'embedts.workspace.json').write_text('{"packages":["port"]}')
        (self.root / 'result.ts').write_text("""
            import { read } from "@example/water/meter";
            import { serviceResult } from "@embedts/sdk/native";
            import { print } from "@embedts/sdk/system";
            export async function main(): Promise<void> {
              const result = await serviceResult(read());
              print(`${result.ok} ${result.value?.total ?? 0} ${result.error?.kind ?? "ok"} ${result.error?.code ?? 0}`);
            }
        """)
        for index, (payload, expected) in enumerate([
            (dict(ok=dict(total=10, checkpoint=0)), 'true 10 ok 0'),
            (dict(error='denied (-13)'), 'false 0 host 0'),
            (dict(ok=dict(total=False, checkpoint=0)), 'false 0 decode 0'),
        ]):
            step = dict(name='water.read', version=1, args=[], **payload)
            data = self.dev('result.ts', f'result{index}', {'services': [step]})
            self.assertEqual(data['meta']['logs'], [expected])
            self.assertEqual(len(data['meta']['services']), 1)
            self.assertEqual(data['meta']['app_live_bytes'], 0)
        self.dev('result.ts', 'missing', failure='service order or arguments differ')
        (self.root / 'local.ts').write_text("""
            import { serviceResult } from "@embedts/sdk/native";
            async function local(): Promise<number> { return 0; }
            export async function main(): Promise<void> { await serviceResult(local()); }
        """)
        self.dev('local.ts', 'local', failure='importedExtension')

    def test_optional_component_props(self):
        (self.root / 'props.tsx').write_text("""
            import {runPage} from "@embedts/sdk/view";
            function Title(props: {title?: string | undefined}) {
              const label = props.title ?? ("title" in props ? "explicit" : "absent");
              return <view><label key="title" text={label} x={0} y={0} width={120} height={40}/></view>;
            }
            export async function main(): Promise<void> {
              await runPage(() => <view><Title /></view>, action => {}, async () => false);
              await runPage(() => <view><Title title={undefined} /></view>, action => {}, async () => false);
              await runPage(() => <view><Title title="literal" /></view>, action => {}, async () => false);
            }
        """)
        data = self.dev('props.tsx', 'props')
        self.assertEqual([frame['nodes'][0]['text'] for frame in data['frames']
                          if frame['kind'] == 'mount'], ['absent', 'explicit', 'literal'])

    def test_view_input_and_bad_event(self):
        fixture = json.loads((UI / 'signals.input.json').read_text())
        source = UI / 'signals.tsx'
        data = self.dev(source, 'view', fixture)
        self.assertTrue(data['meta']['done'])
        self.assertEqual(data['meta']['unused_view'], 0)
        frames = data['frames']
        self.assertEqual(frames[2]['nodes'][0]['text'], '4/4')
        self.assertEqual(frames[3]['nodes'][1]['text'], '87%')
        self.assertEqual(frames[-1]['kind'], 'unmount')
        self.dev(source, 'view', failure='output already exists')
        self.dev(source, 'bad', {'view': [[0, 0, 0]]}, failure='inert widget')
        self.assertFalse((self.root / 'bad').exists())

    def test_rgb565_deltas_and_sequential_leases(self):
        data = self.dev(UI / 'pulse/scripts/main.tsx', 'pulse', steps=97)
        self.assertFalse(data['meta']['done'])
        self.assertEqual(data['frames'][1]['damage'], [48, 212, 70, 268])
        for frame, area in zip(data['frames'][:2], [480 * 480, 22 * 56], strict=True):
            self.assertEqual(len(frame['runs']) % 2, 0)
            self.assertEqual(sum(frame['runs'][::2]), area)
        jump = data['frames'][96]
        self.assertEqual(jump['damage'], [48, 212, 446, 268])
        self.assertEqual(sum(jump['runs'][::2]), 398 * 56)
        self.assertEqual(jump['writes'], 3736)
        self.assertEqual(sorted(jump['regions']), [
            [48, 212, 60, 268], [60, 231, 66, 249],
            [428, 212, 440, 268], [440, 231, 446, 249]])
        data = self.dev(UI / 'leases.tsx', 'leases')
        self.assertEqual(data['meta']['logs'], ['leases blocked=40 frames=20'])
        self.assertEqual([frame['kind'] for frame in data['frames']], ['mount', 'unmount', 'canvas'] * 20)

    def test_idle_page_keeps_lifecycle_and_native_bit_31(self):
        labels = ''.join(f'<label key="k{i}" text={{hot.get() ? "hot" : "cool"}} />'
                         for i in range(31))
        (self.root / 'idle.tsx').write_text('''
        import {runPage, signal, computed} from "@embedts/sdk/view";
        import {print, sleep} from "@embedts/sdk/system";
        export async function main(): Promise<void> {
          const x=signal(50);
          const hot=computed(()=>x.get()>55);
          let i=0;
          await runPage(()=><view onMount="enter" onUnmount="exit">
            <column x={0} y={0} width={300} height={448}>
        ''' + labels + '''
              <switch key="s" checked={hot.get()} onChange="toggle"/>
            </column>
          </view>, (action,value)=>{print(action);}, async()=>{
            await sleep(1); i++;
            if(i===32)x.set(51);
            if(i===64)x.set(56);
            return i<=100;
          });
        }''')
        result = self.dev('idle.tsx', 'idle', {'view': [[12, 31, 1]]}, steps=512)
        self.assertTrue(result['meta']['done'])
        self.assertEqual(result['meta']['logs'], ['enter', 'toggle', 'exit'])
        self.assertEqual(result['meta']['app_live_bytes'], 0)
        mount, restore, update, end = [f for f in result['frames'] if f['kind'] != 'input']
        self.assertEqual([f['kind'] for f in (mount, restore, update, end)],
                         ['mount', 'render', 'render', 'unmount'])
        self.assertEqual(restore['nodes'], mount['nodes'])
        self.assertEqual(update['ms'], 64)
        self.assertEqual(update['nodes'][31]['value'], 1)
        self.assertEqual([n['text'] for n in update['nodes'][:31]], ['hot'] * 31)

    def test_mixed_list_updates_only_for_changed_signals(self):
        source = UI / 'mixer/scripts/main.tsx'
        data = self.dev(source, 'mix', {'view': [[0, 3, 0], [2, 5, 25]]}, steps=32)
        self.assertEqual(data['meta']['unused_view'], 0)
        start, step, gain = [frame['nodes'] for frame in data['frames'] if frame['kind'] in ('mount', 'render')]
        self.assertEqual(start[2]['kind'], 'Canvas')
        self.assertEqual(start[2]['canvas']['rects'][-3][0], 15)
        self.assertEqual(step[2]['canvas']['rects'][-3][0], 47)
        self.assertEqual(gain[2]['canvas']['rects'][4][3], 65)
        self.assertEqual(gain[4]['text'], 'Gain  25%')
        self.dev(source, 'bad-target', {'view': [[0, 2, 0]]}, failure='inert widget')

    def test_isolated_native_motion_and_literal_log_text(self):
        (self.root / 'motion.ts').write_text('''
        import {readMotion} from "@embedts/sdk/device";
        import {print,nowMs} from "@embedts/sdk/system";
        export async function main():Promise<void>{
          const empty=await readMotion(2);
          if(empty.fresh)throw new Error("early");
          const item=await readMotion(10);
          print(`</script><script>oops</script> ${nowMs()} ${item.ax} ${item.gz}`);
        }''')
        data = self.dev('motion.ts', 'result', {'motion': [[10, -31, 0, 1024, 15, 8, 3]]})
        self.assertEqual(data['meta']['logs'], ['</script><script>oops</script> 10 -31 3'])
        self.assertEqual(data['meta']['unused_motion'], 0)
        html = (self.root / 'result/index.html').read_text()
        self.assertNotIn('<script>oops', html)
        self.assertIn(r'\u003c/script>', html)

    def test_canvas_palette_fonts_edges_and_memory(self):
        (self.root / 'screen.ts').write_text('''
        import {open} from "@embedts/sdk/display";
        import {readTouch} from "@embedts/sdk/device";
        import {print,nowMs} from "@embedts/sdk/system";
        export async function main(): Promise<void> {
          const s=open();
          s.begin("#000");
          s.rect(1,1,5,5,"#fff");
          s.line(-2147483647,7,2147483647,7,"#f00");
          s.fillCircle(10,12,3,"#0f0"); s.circle(20,12,3,"#00f");
          s.fillRoundRect(30,10,9,9,3,"#fff"); s.roundRect(42,10,9,9,3,"#f00");
          s.fillTriangle(3,20,9,20,6,25,"#fff");
          s.waveform(20,24,1,5,[0,1,2,1,0,1,2,1,0,1,2,1],0,1,"#fff");
          s.text(4,40,"A",{fontSize:12,color:"#fff"});
          s.text(60,40,"~",{fontSize:64,color:"#fff"});
          await s.present();
          const t=await readTouch(0);
          print(`${t.presses}/${t.releases}/${t.startX}/${t.endX}/${t.edgeMs}`);
          const down=await readTouch(100);
          print(`${nowMs()}/${down.pressed}`);
          const up=await readTouch(100);
          print(`${nowMs()}/${up.pressed}/${up.releases}`);
          s.close();
        }''')
        data = self.dev('screen.ts', 'palette', {'touch': [
            [1, 1, 5, 1], [3, 3, 6, 1], [8, 0, 0, 0], [20, 6, 7, 1], [38, 0, 0, 0]]})
        m = data['meta']
        self.assertEqual(m['logs'], ['1/1/1/3/8', '20/true', '38/false/2'])
        self.assertEqual(m['unused_touch'], 0)
        self.assertEqual(m['app_live_bytes'], 0)
        self.assertTrue(0 < m['app_peak_bytes'] < 480 * 480 * 2)
        frame, = data['frames']
        self.assertEqual(frame['canvas_bytes'], 480 * 480 * 2)
        runs = frame['runs']
        pixels = [v for n, v in zip(runs[::2], runs[1::2]) for _ in range(n)]
        for x, y, expected in [(1,1,65535), (2,2,0), (479,7,0xf800), (10,12,0x7e0),
                               (20,12,0), (20,15,31), (30,10,0), (34,10,65535),
                               (46,14,0), (46,10,0xf800), (6,25,65535), (31,23,65535)]:
            self.assertEqual(pixels[480*y+x], expected, (x, y))
        for start, width, height in [(4,6,12), (60,32,64)]:
            self.assertTrue(any(pixels[y*480+x] for y in range(40,40+height)
                                for x in range(start,start+width)))
        self.dev('screen.ts', 'outside', {'touch': [[0,480,0,1]]}, failure='outside preview')
        self.dev('screen.ts', 'invalid', {'touch': [[0,1,1,2]]}, failure='invalid fixture')

    def test_motion_timeout_interrupted_by_contact(self):
        (self.root / 'wait.ts').write_text('''
        import {readMotion} from "@embedts/sdk/device";
        import {print,nowMs} from "@embedts/sdk/system";
        export async function main(): Promise<void>{
          for(let i=0;i<3;i++) {
            const m=await readMotion(200);
            print(`${nowMs()}/${m.pressed}/${m.fresh}`);
          }
        }''')
        data = self.dev('wait.ts', 'interrupted', {'touch': [[10,4,5,1],[20,0,0,0]],
                        'motion': [[15,1,2,3,4,5,6]]})
        self.assertEqual(data['meta']['logs'], ['10/true/false', '15/true/true', '20/false/false'])
