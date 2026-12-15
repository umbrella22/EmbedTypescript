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
        compiler = Path(os.environ.get('EMBEDTS_TEST_COMPILER', ROOT / 'rust/target/debug/embedts'))
        self.cli = shutil.copy2(compiler, self.root / 'embedts')
        shutil.copytree(ROOT / 'typescript/packages/sdk', self.root / 'sdk',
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
        data = self.dev(UI / 'pulse/scripts/main.tsx', 'pulse', steps=2)
        self.assertFalse(data['meta']['done'])
        self.assertEqual(data['frames'][1]['damage'], [48, 212, 70, 268])
        for frame, area in zip(data['frames'], [480 * 480, 22 * 56], strict=True):
            self.assertEqual(len(frame['runs']) % 2, 0)
            self.assertEqual(sum(frame['runs'][::2]), area)
        data = self.dev(UI / 'leases.tsx', 'leases')
        self.assertEqual(data['meta']['logs'], ['leases blocked=40 frames=20'])
        self.assertEqual([frame['kind'] for frame in data['frames']], ['mount', 'unmount', 'canvas'] * 20)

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
