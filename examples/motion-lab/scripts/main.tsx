import { open, rgb, Screen } from "@embedts/sdk/display";
import { at, boolArg, setAt } from "@embedts/sdk/game";
import { nowMs, print } from "@embedts/sdk/system";
import { readMotion, readTouch, supports, feedback, Motion, Touch } from "@embedts/sdk/device";
import { save, load, exportChunk, width, rows } from "./recording";

const bg = rgb("#07121d");
const panel = rgb("#0e2230");
const grid = rgb("#214153");
const cyan = rgb("#65d7fa");
const mint = rgb("#7ce8c0");
const amber = rgb("#ffbf71");
const white = rgb("#eaf3fa");
const period = 40;

function percentile(hist: number[], total: number, p: number): number {
  let sum = 0;
  for (let i = 0; i < hist.length; i++) {
    sum += at(hist, i);
    if (sum * 100 >= total * p) return i;
  }
  return hist.length;
}

function pushSample(data: number[], pos: number, m: Motion): void {
  setAt(data, pos, m.sampleMs);
  setAt(data, pos + 1, m.ax);
  setAt(data, pos + 2, m.ay);
  setAt(data, pos + 3, m.az);
  setAt(data, pos + 4, m.gx);
  setAt(data, pos + 5, m.gy);
  setAt(data, pos + 6, m.gz);
  setAt(data, pos + 7, Math.floor(m.mx * 10));
  setAt(data, pos + 8, Math.floor(m.my * 10));
  setAt(data, pos + 9, Math.floor(m.mz * 10));
  setAt(data, pos + 10, (m.accelValid ? 1 : 0) + (m.gyroValid ? 2 : 0) + (m.magValid ? 4 : 0));
}

const ink = rgb("#dceef5");
const muted = rgb("#1a3342");

// The same six slots draw the pads and handle a fresh release. A hit-only
// pass never paints or formats labels, and both ends must be in the same pad.
function controls(s: Screen, touch: Touch, hitTest: boolean, page: number, gain: number,
                  held: boolean, recording: boolean, playing: boolean, note: string): number {
  let action = -1;
  <canvas screen={s} touch={touch} hitTest={hitTest}>
    <rect x={70} y={60} width={340} height={46} fill={bg} />
    <text x={83} y={72} text="MOTION LAB" fontSize={18} color={white} />
    <text x={275} y={72} text={page === 0 ? "ACC  mg" : page === 1 ? "GYRO  dps" : "MAG  uT"} fontSize={18} color={mint} />
    <grid x={72} y={316} width={330} height={96} columns={3} gap={6} rowGap={4}>
      <pad text={held ? "Live" : "Hold"} onTap={() => { action = 0; }} radius={9} insetX={16} insetY={13}
        fontSize={18} fill={held ? mint : muted} color={held ? muted : ink} />
      <pad text={recording ? "Cancel" : "Rec"} onTap={() => { action = 1; }} radius={9} insetX={16} insetY={13}
        fontSize={18} fill={recording ? mint : muted} color={recording ? muted : ink} />
      <pad text={playing ? "Stop" : "Replay"} onTap={() => { action = 2; }} radius={9} insetX={16} insetY={13}
        fontSize={18} fill={playing ? mint : muted} color={playing ? muted : ink} />
      <pad text="Source" onTap={() => { action = 3; }} radius={9} insetX={16} insetY={13}
        fontSize={18} fill={muted} color={ink} />
      <pad text={`Gain ${gain}`} onTap={() => { action = 4; }} radius={9} insetX={16} insetY={13}
        fontSize={18} fill={gain > 1 ? mint : muted} color={gain > 1 ? muted : ink} />
      <pad text="Export" onTap={() => { action = 5; }} radius={9} insetX={16} insetY={13}
        fontSize={18} fill={muted} color={ink} />
    </grid>
    <rect x={85} y={420} width={310} height={24} fill={bg} />
    <text x={113} y={422} text={note} fontSize={12} color={cyan} />
  </canvas>;
  return action;
}

export async function main(): Promise<void> {
  const selfTest = boolArg("self_test", false);
  const haptic = await supports("output.feedback", 1);
  const initial = await readTouch(0);
  let releases = initial.releases;
  const xs: number[] = Array.from({ length: 64 }, (_, i) => 0);
  const ys: number[] = Array.from({ length: 64 }, (_, i) => 0);
  const zs: number[] = Array.from({ length: 64 }, (_, i) => 0);
  const hist: number[] = Array.from({ length: 501 }, (_, i) => 0);
  let clip: number[] = [];
  let saved: number[] = [];
  let exporting: number[] = [];
  let offset = -1;
  let cursor = 0, page = 0, gain = 1, record = -1, play = -1;
  let held = false, dirty = true, note = "LIVE   /   3 AXES";
  let frames = 0, missed = 0, samples = 0, worst = 0, last = 0;
  let acc = 0, gyro = 0, mag = 0, backlog = 0, gaps = 0;
  let pitch = 0, roll = 0, stage = 0;
  const screen = open();
  try {
    const size = screen.info();
    if (size.width !== 480 || size.height !== 480) throw new Error("requires 480x480 display");
    const start = nowMs();
    let deadline = start, report = start + 10000;
    while (true) {
      const m = await readMotion(Math.max(0, Math.min(20, deadline - nowMs())));
      if (m.fresh) {
        samples++;
        if (m.accelValid) acc++;
        if (m.gyroValid) gyro++;
        if (m.magValid) mag++;
        if (m.sequence !== samples + m.dropped) gaps++;
        backlog = Math.max(backlog, m.pending);
      }
      let action = -1;
      if (releases !== m.releases) {
        releases = m.releases;
        action = controls(screen, m, true, page, gain, held, record >= 0, play >= 0, note);
        print(`motion.tap action=${action} edge=${m.edgeMs} now=${nowMs()}`);
        if (action >= 0 && haptic) {
          try { await feedback(); } catch { print("motion.feedback unavailable"); }
        }
      }
      if (selfTest && nowMs() - start >= (stage + 1) * 550 && stage < 10) {
        action = at([0, 0, 3, 4, 3, 3, 1, 2, 5, 4], stage);
        if ((stage === 7 && record >= 0) || (stage === 8 && play >= 0)) action = -1;
        else stage++;
      }
      if (action >= 0) {
        dirty = true;
        if (action === 0) held = !held;
        if (action === 1) {
          held = false;
          play = -1;
          record = record >= 0 ? -1 : 0;
          // Never mutate the verified snapshot held by replay or a running export.
          if (record >= 0) clip = Array.from({ length: rows * width }, (_, i) => 0);
          else clip = [];
          note = record >= 0 ? "RECORDING   /   100 SAMPLES" : "CANCELLED";
        }
        if ((action === 2 || (action === 5 && offset < 0)) && record < 0) {
          if (play >= 0 && action === 2) {
            play = -1;
            note = "LIVE";
          } else {
            if (saved.length === 0) saved = await load();
            if (saved.length === 0) note = "NO RECORDING";
            else if (action === 2) {
              play = 0;
              held = false;
              note = "REPLAY   /   100 SAMPLES";
            } else {
              exporting = saved;
              offset = 0;
              note = "EXPORTING   /   USB CSV";
            }
          }
        }
        if (action === 3) {
          page = (page + 1) % 3;
          for (let i = 0; i < 64; i++) {
            setAt(xs, i, 0); setAt(ys, i, 0); setAt(zs, i, 0);
          }
        }
        if (action === 4) gain = gain === 4 ? 1 : gain * 2;
        print(`motion.action key=${action} page=${page} gain=${gain} hold=${held} state=${note}`);
      }
      if (m.fresh && record >= 0) {
        pushSample(clip, record * width, m);
        record++;
        if (record === rows) {
          // Invalidate only on a write, not on a cancelled recording.
          saved = [];
          const ok = await save(clip);
          // save already compared the persisted text byte for byte. Keep these
          // validated samples instead of reading and parsing the same file again.
          if (ok) saved = clip;
          clip = [];
          print(`motion.saved verified=${ok} rows=${rows}`);
          note = ok ? "SAVED   /   100 SAMPLES" : "STORAGE ERROR";
          record = -1;
          dirty = true;
        }
      }
      if (m.fresh && !held) {
        const base = play * width;
        const ax = play < 0 ? m.ax : at(saved, base + 1);
        const ay = play < 0 ? m.ay : at(saved, base + 2);
        const az = play < 0 ? m.az : at(saved, base + 3);
        const liveX = page === 0 ? ax : page === 1 ? m.gx : m.mx;
        const liveY = page === 0 ? ay : page === 1 ? m.gy : m.my;
        const liveZ = page === 0 ? az : page === 1 ? m.gz : m.mz;
        const pos = base + 1 + page * 3;
        const scale = page === 2 ? 10 : 1;
        setAt(xs, cursor, play < 0 ? liveX : at(saved, pos) / scale);
        setAt(ys, cursor, play < 0 ? liveY : at(saved, pos + 1) / scale);
        setAt(zs, cursor, play < 0 ? liveZ : at(saved, pos + 2) / scale);
        cursor = (cursor + 1) % 64;
        pitch = Math.floor(Math.atan2(-ax, Math.sqrt(ay * ay + az * az)) * 57.296);
        roll = Math.floor(Math.atan2(ay, az) * 57.296);
        if (play >= 0) {
          play++;
          if (play >= rows) {
            play = -1; note = "LIVE   /   REPLAY COMPLETE"; dirty = true;
            print("motion.replay complete");
          }
        }
      }
      if (offset >= 0) {
        offset = exportChunk(exporting, offset);
        if (offset < 0) {
          exporting = [];
          if (note === "EXPORTING   /   USB CSV") {
            note = "EXPORTED   /   USB CSV";
            dirty = true;
          }
        }
      }
      if (nowMs() >= deadline) {
        if (!held || dirty) {
          screen.begin();
          if (frames === 0) screen.fillRect(0, 0, 480, 480, bg);
          if (dirty) controls(screen, m, false, page, gain, held, record >= 0, play >= 0, note);
          screen.fillRect(72, 106, 336, 200, panel);
          for (let i = 0; i < 5; i++) screen.line(82, 133 + 34 * i, 397, 133 + 34 * i, grid);
          const k = gain * (page === 0 ? 0.06 : page === 1 ? 0.8 : 0.12);
          screen.waveform(82, 201, 5, 68, xs, cursor, k, cyan);
          screen.waveform(82, 201, 5, 68, ys, cursor, k, mint);
          screen.waveform(82, 201, 5, 68, zs, cursor, k, amber);
          const end = (cursor + 63) % 64;
          screen.text(84, 110, `X ${Math.floor(at(xs, end))}`, { fontSize: 12, color: cyan });
          screen.text(188, 110, `Y ${Math.floor(at(ys, end))}`, { fontSize: 12, color: mint });
          screen.text(292, 110, `Z ${Math.floor(at(zs, end))}`, { fontSize: 12, color: amber });
          screen.text(84, 280, `PITCH ${pitch}    ROLL ${roll}    DROP ${m.dropped}`, { fontSize: 12, color: white });
          if (!(await screen.present())) throw new Error("frame rejected");
          const done = nowMs();
          if (frames > 0) {
            const dt = done - last;
            worst = Math.max(worst, dt);
            const bucket = Math.min(500, dt);
            setAt(hist, bucket, at(hist, bucket) + 1);
          }
          frames++; last = done; dirty = false;
        }
        deadline += period;
        const skipped = Math.max(0, Math.floor((nowMs() - deadline) / period) + 1);
        missed += skipped;
        deadline += skipped * period;
      }
      if (nowMs() >= report) {
        const elapsed = nowMs() - start;
        const p50 = percentile(hist, frames - 1, 50);
        const p95 = percentile(hist, frames - 1, 95);
        const p99 = percentile(hist, frames - 1, 99);
        print(`motion.frames ms=${elapsed} n=${frames} miss=${missed} p50=${p50} p95=${p95} p99=${p99} max=${worst}`);
        print(`motion.imu n=${samples} drop=${m.dropped} gaps=${gaps} pending=${backlog} a=${acc} g=${gyro} m=${mag}`);
        print(`motion.heap live=${m.heapBytes} peak=${m.peakBytes} stage=${stage}`);
        report += 10000;
      }
    }
  } finally {
    screen.close();
  }
}
