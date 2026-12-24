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

    def test_frame_scoped_draw_matches_manual_commands(self):
        (self.root / 'panel.tsx').write_text("""
            import type { Draw, Frame } from "@embedts/sdk/display";
            export function Stripe(p: { count: number }): Draw {
              if (p.count === 0) return;
              for (let x = 0; x < p.count; x++) {
                <rect x={x} y={2} width={2} height={1} fill="#f00"/>;
              }
            }
            export function panel(frame: Frame, n: number): void {
              frame.fillRect(0, 0, 8, 4, "#123");
              <Stripe count={n}/>;
              if (n > 1) <rect x={1} y={2} width={1} height={1} fill="#0f0"/>;
            }
        """)
        program = """
            import { open } from "@embedts/sdk/display";
            ENTRY
            export async function main() {
              const screen = open();
              try {
                for (let n = 0; n < 4; n++) {
                  PAINT
                }
              } finally { screen.close(); }
            }
        """
        (self.root / 'frame.tsx').write_text(program.replace('ENTRY', 'import {panel} from "./panel";')
            .replace('PAINT', """
              await screen.frame("#000", f => {
                panel(f, n);
                if (n === 2) return;
                f.fillRect(3, 2, 1, 1, "#00f");
              });
            """))
        (self.root / 'manual.ts').write_text(program.replace('ENTRY', '').replace('PAINT', """
              screen.begin("#000");
              screen.fillRect(0, 0, 8, 4, "#123");
              for (let x = 0; x < n; x++) screen.fillRect(x, 2, 2, 1, "#f00");
              if (n > 1) screen.fillRect(1, 2, 1, 1, "#0f0");
              if (n !== 2) screen.fillRect(3, 2, 1, 1, "#00f");
              await screen.present();
            """))
        frames = self.dev('frame.tsx', 'frames')
        manual = self.dev('manual.ts', 'manual')
        self.assertEqual(len(frames['frames']), 4)
        self.assertEqual(frames['meta']['polls'], manual['meta']['polls'])
        for a, b in zip(self.pixels(frames), self.pixels(manual), strict=True):
            self.assertTrue(a == b)
        for frame in frames['frames']:
            self.assertEqual(frame['scene_fallback_reason'], 'dynamic_drawing')
            self.assertIsNone(frame['expanded_commands'])

    def test_frame_static_computed_and_nested_draw(self):
        (self.root / 'meter.tsx').write_text("""
            import { Draw, open } from "@embedts/sdk/display";
            import { reactive, computed } from "@embedts/sdk/view";
            function Dot(p: {x: number}): Draw {
              <rect x={p.x} y={0} width={1} height={1} fill="#fff"/>;
            }
            function Pair(p: {x: number}): Draw {
              <Dot x={p.x}/>;
              <Dot x={p.x + 2}/>;
            }
            export async function main() {
              const panel = reactive({raw: 0});
              const x = computed(() => Math.floor(panel.raw / 2));
              const screen = open();
              try {
                for (let n = 0; n < 4; n++) {
                  panel.raw = n;
                  await screen.frame("#000", () => { <Pair x={x()}/>; });
                }
              } finally { screen.close(); }
            }
        """)
        data = self.dev('meter.tsx', 'frames')
        self.assertEqual(len(data['frames']), 4)
        for i, (frame, pixels) in enumerate(zip(data['frames'], self.pixels(data))):
            self.assertEqual(frame['expanded_commands'], 2)
            self.assertIsNone(frame['scene_fallback_reason'])
            self.assertEqual(frame['writes'] == 0, bool(i % 2))
            self.assertEqual(pixels[:4], [65535, 0] * 2 if i < 2 else [0, 65535] * 2)

    def test_frame_error_is_caught_without_publishing_then_reopen(self):
        (self.root / 'reopen.tsx').write_text("""
            import { open } from "@embedts/sdk/display";
            import { print } from "@embedts/sdk/system";
            export async function main() {
              const screen = open();
              try {
                await screen.frame("#f00", ctx => {
                  ctx.fillRect(0, 0, 1, 1, "#fff");
                  throw new Error("interrupted");
                });
              } catch (error) { print(String(error)); }
              const next = open();
              try {
                await next.frame("#000", () => {
                  <rect x={1} y={0} width={1} height={1} fill="#fff"/>;
                });
              } finally { next.close(); }
            }
        """)
        data = self.dev('reopen.tsx', 'reopen')
        self.assertEqual(data['meta']['logs'], ['Error: interrupted'])
        self.assertEqual(len(data['frames']), 1)
        self.assertEqual(next(self.pixels(data))[:2], [0, 65535])

    def test_frame_escape_and_reentrancy(self):
        for i, (decl, stmt, error) in enumerate([
            ('', 'const copy = f;', 'Frame cannot escape'),
            ('', 'const copy: Frame = s;', 'TS2741'),
            ('', 's.begin("#000");', 'use the borrowed Frame'),
            ('function end(s: Screen) { s.close(); }', 'end(s);', 'use the borrowed Frame'),
            ('', 'open();', 'cannot open a screen'),
            ('', 'const later = () => f.fillRect(0,0,1,1,1);', 'declare callbacks outside'),
            ('function escape(f: Frame): Frame { return f; }', 'escape(f);', 'cannot represent type Frame'),
            ('function Fake(): undefined {}', '<Fake/>;', 'expected a graphics function'),
            ('function Tile(): Draw { <rect x={0} y={0} width={1} height={1} fill="#fff"/>; }',
             'Tile();', 'unsupported call to Tile'),
            ('', '<view/>;', 'unsupported <view>'),
            ('function Fake(): Draw { return; }', '<Fake/>;', 'must contain a drawing tag'),
            ('function Legacy() { const lease = open(); return <><rect x={0} y={0} width={1} height={1} fill="#fff"/></>; }',
             '<Legacy/>;', 'cannot open a screen'),
            ('', 'async', 'TS2345'),
            ('', 'unawaited', 'screen.frame() must be awaited'),
        ]):
            call = 'await s.frame("#000", f => {' + stmt + '});'
            if stmt == 'async':
                call = 'await s.frame("#000", async f => {});'
            if stmt == 'unawaited':
                call = 's.frame("#000", f => {});'
            (self.root / 'bad.tsx').write_text("""
                import { Draw, Frame, Screen, open } from "@embedts/sdk/display";
            """ + decl + """
                export async function main() {
                    const s = open();
                    """ + call + """
                    s.close();
                }
            """)
            with self.subTest(statement=stmt):
                self.dev('bad.tsx', f'bad-{i}', failure=error)

    def test_graphics_guide_runs_as_written(self):
        guide = (ROOT / 'docs/knowledge/graphics-components.md').read_text()
        (self.root / 'meter.tsx').write_text(guide.split('```tsx\n', 1)[1].split('```', 1)[0])
        data = self.dev('meter.tsx', 'meter')
        self.assertTrue(data['meta']['done'])
        first, second = self.pixels(data)
        width = data['meta']['size'][0]
        for y in range(8, 20):
            start = y * width + 8
            self.assertEqual(first[start:start + 100], [0x3671] * 35 + [0x2188] * 65)
            self.assertEqual(second[start:start + 100], [0xfcc6] * 85 + [0x2188] * 15)
        self.assertLess(data['frames'][1]['writes'], data['frames'][0]['writes'])

    def test_graphics_reactive_scalar_fields(self):
        (self.root / 'fields.ts').write_text("""
            import { reactive, computed } from "@embedts/sdk/view";
            import { print } from "@embedts/sdk/system";
            export async function main() {
              const state = reactive({ value: 2, active: true, unit: "C" });
              const text = computed(() => state.active ? `${state.value}${state.unit}` : "--");
              print(text.get());
              print(`${state.value++}`);
              state.value += 4;
              state.unit = "F";
              print(text.get());
              state.active = false;
              print(text.get());
            }
        """)
        data = self.dev('fields.ts', 'fields')
        self.assertEqual(data['meta']['logs'], ['2C', '2', '7F', '--'])
        self.assertEqual(data['meta']['app_live_bytes'], 0)

        for i, (statement, error) in enumerate([
            ('const copy = state;', 'read or assign reactive fields directly'),
            ('const other = reactive({});', 'nonempty object literal'),
            ('const other = reactive({ item: { x: 1 } });', 'reactive fields must be'),
            ('const other = reactive({ ...state });', 'unique scalar field'),
            ('let other = reactive({ n: 0 });', 'direct const bindings'),
            ('const other: { n: number } = reactive({n: 0});', 'infer reactive fields'),
        ]):
            (self.root / 'invalid.ts').write_text("""
                import { reactive } from "@embedts/sdk/view";
                export async function main() {
                    const state = reactive({ value: 1 });
                    """ + statement + """
                }
            """)
            self.dev('invalid.ts', f'invalid-{i}', failure=error)

    def test_graphics_getters_track_fields_and_stay_read_only(self):
        (self.root / 'derived.ts').write_text("""
            import { reactive, computed } from "@embedts/sdk/view";
            import { print } from "@embedts/sdk/system";
            export async function main() {
              const config = reactive({ suffix: "C" });
              const state = reactive({
                get level() { return Math.floor(this.raw / 10); },
                raw: 34, ok: true,
                get title() { return this.ok ? `${this.level}${config.suffix}` : "--"; },
              });
              const read = computed(() => state.title);
              print(read.get());
              state.raw++;
              print(state.title);
              state.ok = false;
              state.raw = 42;
              print(read.get());
              config.suffix = "F";
              state.ok = true;
              print(read.get());
            }
        """)
        data = self.dev('derived.ts', 'derived')
        self.assertEqual(data['meta']['logs'], ['3C', '3C', '--', '4F'])
        self.assertEqual(data['meta']['app_live_bytes'], 0)
        for i, (declaration, operation, error) in enumerate([
            ('get a() { return this.n++; }', '', 'pure scalar expressions'),
            ('get a() { return Math.random(); }', '', 'pure scalar expressions'),
            ('get a(): number { return this.b; }, get b(): number { return this.a; }', '', 'pure scalar expressions'),
            ('get a() { const x = 1; return x; }', '', 'one pure return'),
            ('get a() { return this.n; }', 'm.a = 3;', 'read-only'),
        ]):
            (self.root / 'invalid.ts').write_text("""
                import { reactive } from "@embedts/sdk/view";
                export async function main() {
                    const m = reactive({ n: 2, """ + declaration + """ });
                    """ + operation + """
                }
            """)
            self.dev('invalid.ts', f'getters-{i}', failure=error)

    def pixels(self, data):
        width, height = data['meta']['size']
        buf = [0] * (width * height)
        for frame in data['frames']:
            if frame['damage']:
                x, y, r, b = frame['damage']
                runs = iter(frame['runs'])
                values = [color for n, color in zip(runs, runs) for _ in range(n)]
                self.assertEqual(len(values), (r - x) * (b - y))
                for row in range(y, b):
                    start = (row - y) * (r - x)
                    buf[row * width + x:row * width + r] = values[start:start + r - x]
            yield buf.copy()
    def test_graphics_mixed_scene_matches_full_redraw(self):
        sample = """
            import { open } from "@embedts/sdk/display";
            function Pointer(p: { x: number, caption: string }) {
              return <>
                <rect x={-7} y={0} width={145} height={53} fill="#321"/>
                <text x={61} y={8} text={p.caption} fontSize={15} color="#fff"/>
                <triangle x0={38} y0={4} x1={65} y1={22} x2={44} y2={35} fill="#cf2"/>
                <line x0={-6} y0={17} x1={39} y1={20} color="#ff0"/>
                <rect x={p.x} y={16} width={7} height={9} radius={2} fill="#409"/>
                <rect x={21} y={14} width={94} height={3} fill="#f82"/>
              </>;
            }
            export async function main() {
              const s = open();
              try {
                for (let i = 0; i < 8; i++) {
                  const x = i < 2 ? -2 : i < 4 ? 13 : i < 6 ? 100 : 335;
                  const caption = i < 3 ? "12000" : "9";
                  await s.present(<scene clear="#012" redraw="auto">
                    <Pointer x={x} caption={caption}/>
                    <line x0={x} y0={39} x1={x + 14} y1={55} color="#2da"/>
                  </scene>);
                }
              } finally { s.close(); }
            }
        """
        (self.root / 'auto.tsx').write_text(sample)
        (self.root / 'full.tsx').write_text(sample.replace('"auto"', '"full"'))
        auto = self.dev('auto.tsx', 'auto')
        full = self.dev('full.tsx', 'full')
        self.assertEqual(auto['meta']['polls'], full['meta']['polls'])
        self.assertEqual(len(auto['frames']), 8)
        for i, (a, b) in enumerate(zip(self.pixels(auto), self.pixels(full), strict=True)):
            self.assertTrue(a == b, f'frame {i}')
            writes = auto['frames'][i]['writes']
            if i:
                self.assertLess(writes, full['frames'][i]['writes'])
            self.assertEqual(writes == 0, i in (1, 5, 7))
            self.assertEqual(full['frames'][i]['scene_fallback_reason'], 'forced_full')
        # The rounded rectangle reaches text through the earlier line and triangle.
        self.assertGreaterEqual(auto['frames'][2]['damage'][2], 101)

    def test_graphics_track_changes_is_lexical_and_evaluates_every_input(self):
        (self.root / 'changes.ts').write_text("""
            import { trackChanges } from "@embedts/sdk/view";
            import { print } from "@embedts/sdk/system";
            const first = trackChanges();
            const second = trackChanges();
            export function main() {
              let calls = 0;
              function input(): number { calls++; return 1; }
              for (let i=0; i<4; i++) {
                const force = i === 0;
                if (first(input(), i > 1) || force) print("first");
                if (second(i > 2 ? -0 : 0, 0 / 0)) print("second");
              }
              print(`${calls}`);
            }
        """)
        data = self.dev('changes.ts', 'changes')
        self.assertEqual(data['meta']['logs'], ['first', 'second', 'first', 'second', '4'])
        for i, (body, error) in enumerate([
            ('let dirty = trackChanges();', 'direct inferred const'),
            ('const dirty = trackChanges(); const copy = dirty;', 'handles cannot escape'),
            ('const dirty = trackChanges(); dirty(1); dirty(true);', 'one fixed argument signature'),
            ('const dirty = trackChanges(); dirty(1,2,3,4,5,6,7,8,9);', '1..8 scalar inputs'),
        ]):
            (self.root / 'bad.ts').write_text(
                'import {trackChanges} from "@embedts/sdk/view"; export function main() {' + body + '}')
            self.dev('bad.ts', f'bad-{i}', failure=error)

    def test_graphics_caption_cache_cost_on_repeated_and_changing_inputs(self):
        sample = """
            import { open } from "@embedts/sdk/display";
            function Temp(p: { v: number }) {
              const label = `${Math.floor(p.v / 10)}.${p.v % 10}C`;
              return <><text x={4} y={3} text={label} color="#fff" /></>;
            }
            export async function main() {
              const s = open();
              try {
                for (let i = 0; i < 16; i++) {
                  const v = 220 + STEP;
                  s.begin("#000");
                  <canvas screen={s}><Temp v={v}/></canvas>;
                  await s.present();
                }
              } finally { s.close(); }
            }
        """
        for rate, step in [('slow', 'Math.floor(i / 8)'), ('fast', 'i')]:
            code = sample.replace('STEP', step)
            (self.root / 'temp.tsx').write_text(code)
            cached = self.dev('temp.tsx', rate)
            (self.root / 'temp.tsx').write_text(code.replace('const label', 'let label'))
            control = self.dev('temp.tsx', rate + '-control')
            self.assertEqual([f['runs'] for f in cached['frames']],
                             [f['runs'] for f in control['frames']])
            self.assertEqual(cached['meta']['app_live_bytes'], 0)
            compare = self.assertLess if rate == 'slow' else self.assertLessEqual
            compare(cached['meta']['app_allocations'], control['meta']['app_allocations'])

    def test_canvas_text_keeps_the_value_read_before_later_props(self):
        program = """
            import { open } from "@embedts/sdk/display";
            export async function main() {
              let title = "before";
              function move(): number { title = "after"; return 2; }
              const s = open();
              try {
                s.begin("#000");
                <canvas screen={s}>
                  <text text={FIRST} x={move()} y={3} color="#fff" />
                  <text text={title} x={2} y={24} color="#fff" />
                </canvas>;
                await s.present();
              } finally { s.close(); }
            }
        """
        for name, expr in [('snapshot', 'title'), ('literal', '"before"'), ('late', '"after"')]:
            (self.root / f'{name}.tsx').write_text(program.replace('FIRST', expr))
        actual = self.dev('snapshot.tsx', 'snapshot')
        reference = self.dev('literal.tsx', 'literal')
        late = self.dev('late.tsx', 'late')
        self.assertEqual(actual['meta']['app_live_bytes'], 0)
        self.assertEqual(actual['frames'][0]['runs'], reference['frames'][0]['runs'])
        self.assertNotEqual(actual['frames'][0]['runs'], late['frames'][0]['runs'])

    def test_graphics_cached_locals_observe_each_prop_and_external_effect(self):
        (self.root / 'memo.tsx').write_text("""
            import { open } from "@embedts/sdk/display";
            import { print } from "@embedts/sdk/system";
            let calls = 0;
            function mark(): number { calls++; return calls; }
            function Gauge(p: { x: number, high: boolean }) {
              const y = Math.floor(Math.sin(p.x) + 8);
              const label = `${p.high ? "H" : "L"}${p.x}`;
              return <><text x={p.x} y={y} text={label}/></>;
            }
            function Probe() {
              const label = `${mark()}`;
              return <><text x={0} y={80} text={label}/></>;
            }
            export async function main() {
              const s = open();
              try {
                for (let i=0; i<5; i++) {
                  const x = i === 4 ? 20 : 8;
                  await s.present(<scene clear="#013"><Gauge x={x} high={i>=2}/></scene>);
                }
                for (let i=0; i<2; i++) {
                  await s.present(<scene clear="#013"><Probe/></scene>);
                }
                print(`${calls}`);
              } finally { s.close(); }
            }
        """)
        data = self.dev('memo.tsx', 'memo')
        self.assertEqual(data['meta']['logs'], ['2'])
        self.assertEqual([f['writes'] > 0 for f in data['frames']],
                         [True, False, True, False, True, True, True])
        pixels = list(self.pixels(data))
        self.assertFalse(pixels[1] == pixels[2])
        self.assertFalse(pixels[3] == pixels[4])

    def test_graphics_nested_scene_matches_full_redraw(self):
        sample = """
            import { open } from "@embedts/sdk/display";
            function Stripe({ x }: { x: number }) {
              return <><rect x={x} y={2} width={6} height={4} fill="#f00"/></>;
            }
            function Panel(p: { x: number }) {
              const left = p.x + 1;
              return <>
                <Stripe x={left} />
                <rect x={5} y={2} width={2} height={4} fill="#fff" />
              </>;
            }
            export async function main() {
              const screen = open();
              try {
                for (let i = 0; i < 3; i++) {
                  const x = i < 2 ? 1 : 3;
                  await screen.present(<scene clear="#000" redraw="auto"><Panel x={x} /></scene>);
                }
              } finally { screen.close(); }
            }
        """
        (self.root / 'auto.tsx').write_text(sample)
        (self.root / 'full.tsx').write_text(sample.replace('"auto"', '"full"'))
        auto = self.dev('auto.tsx', 'auto')
        full = self.dev('full.tsx', 'full')
        self.assertEqual(auto['meta']['polls'], full['meta']['polls'])
        self.assertEqual(len(auto['frames']), 3)
        self.assertEqual(auto['frames'][1]['writes'], 0)
        self.assertEqual(auto['frames'][2]['damage'], [2, 2, 10, 6])
        self.assertGreater(full['frames'][1]['writes'], 0)
        for actual, expected in zip(self.pixels(auto), self.pixels(full), strict=True):
            self.assertTrue(actual == expected)

    def test_graphics_scene_falls_back_for_effects_and_expanded_tile_limit(self):
        base = """
            import { open } from "@embedts/sdk/display";
            import { print } from "@embedts/sdk/system";
            function mark(): number { print("mark"); return 0; }
            function Tile(p: { x: number }) {
                return <><rect x={p.x} y={0} width={2} height={2} fill="#abc"/></>;
            }
            function Pair() { return <><Tile x={0}/><Tile x={1}/></>; }
            export async function main() {
              const screen = open();
              try {
                for (let i = 0; i < 2; i++) {
                  await screen.present(<scene clear="#000">CONTENT</scene>);
                }
              } finally { screen.close(); }
            }
        """
        for i, (content, reuse, logs) in enumerate([
            ('<Pair/>' * 16, True, []),
            ('<Pair/>' * 16 + '<Tile x={0}/>', False, []),
            ('<Tile x={mark()}/>', False, ['mark', 'mark']),
            ('<Pair/><text x={2} y={3} text="X"/>', True, []),
            ('<Pair/><text x={2} y={3} text={"X\\nY"}/>', False, []),
        ]):
            (self.root / 'scene.tsx').write_text(base.replace('CONTENT', content))
            data = self.dev('scene.tsx', f'tiles-{i}')
            self.assertEqual(data['frames'][1]['writes'] == 0, reuse)
            self.assertEqual(data['meta']['logs'], logs)
            counts = [32, 33, 1, 3, 3]
            reasons = [None, 'command_budget_exceeded', 'unproven_expression', None, 'unknown_bounds']
            for frame in data['frames']:
                self.assertEqual(frame['expanded_commands'], counts[i])
                self.assertEqual(frame['scene_fallback_reason'], reasons[i])

    def test_graphics_fragments_stream_to_the_current_screen(self):
        (self.root / 'tile.tsx').write_text("""
            import { rgb } from "@embedts/sdk/display";
            export function Tile(p: { x: number, level: number }) {
                const color = p.level > 5 ? rgb("#f00") : rgb("#0f0");
                return <>
                  <rect x={p.x} y={0} width={4} height={1} fill={color}/>
                  <rect x={p.x + 1} y={0} width={1} height={1} fill="#fff"/>
                </>;
            }
        """)
        (self.root / 'panels.tsx').write_text("""
            import { open } from "@embedts/sdk/display";
            import { Tile as Bar } from "./tile";
            function Panel({ level }: {level: number}) {
                return <><Bar x={0} level={level}/><Bar x={3} level={level}/></>;
            }
            export async function main() {
                const screen = open();
                try {
                    await screen.present(<scene clear="#000">
                      <rect x={8} y={0} width={1} height={1} fill="#fff"/>
                      <Panel level={3}/>
                    </scene>);
                    screen.begin("#000");
                    <canvas screen={screen}><Panel level={9}/></canvas>;
                    await screen.present();
                } finally { screen.close(); }
            }
        """)
        data = self.dev('panels.tsx', 'panels')
        self.assertTrue(data['meta']['done'])
        self.assertEqual(data['meta']['app_live_bytes'], 0)
        self.assertEqual(len(data['frames']), 2)
        for frame, color in zip(data['frames'], [0x07e0, 0xf800]):
            self.assertEqual(frame['runs'][:10], [1, color, 1, 65535, 2, color, 1, 65535, 2, color])
        self.assertEqual(data['frames'][0]['runs'][10:14], [1, 0, 1, 65535])

    def test_graphics_components_cannot_escape_or_mount_as_widgets(self):
        for i, (statement, error) in enumerate([
            ('const saved = <Dot/>;', 'expected a declared function component'),
            ('<canvas screen={s}><Button/></canvas>;', 'expected a graphics function'),
            ('<canvas screen={s}><Empty/></canvas>;', 'empty graphics fragment'),
        ]):
            extra = 'function Empty(){ return <></>; }' if i == 2 else ''
            (self.root / 'bad.tsx').write_text("""
                import { open } from "@embedts/sdk/display";
                import { signal } from "@embedts/sdk/view";
                function Dot(){ return <><rect x={0} y={0} width={2} height={2} fill="#fff"/></>; }
                function Button(){ return <view><label key="a" text="A" x={0} y={0} width={10} height={10}/></view>; }
            """ + extra + """
                export async function main() {
                    const s = open();
                    """ + statement + """
                    s.close();
                }
            """)
            self.dev('bad.tsx', f'bad-{i}', failure=error)

    def test_headless_language_example_and_telemetry_outside_the_workspace(self):
        (self.root / 'sample.ts').write_text(self.language_example('先跑一个无屏例子'))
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

    def language_example(self, title):
        guide = (ROOT / 'docs/guides/typescript.md').read_text()
        section = guide.split(f'## {title}\n', 1)[1].split('\n## ', 1)[0]
        return section.split('```ts\n', 1)[1].split('```', 1)[0]

    def test_language_guide_integer_loop(self):
        loop = self.language_example('有界整数循环')
        (self.root / 'loop.ts').write_text(
            'import { print } from "@embedts/sdk/system";\n'
            'export function main(): void {\n' + loop + '}\n')
        data = self.dev('loop.ts', 'loop')
        self.assertEqual(data['meta']['logs'], ['31', '32', '33', '34'])

    def test_language_guide_presence_and_window(self):
        patch = self.language_example('没传、传空、测到零')
        window = self.language_example('集合与固定窗口')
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
