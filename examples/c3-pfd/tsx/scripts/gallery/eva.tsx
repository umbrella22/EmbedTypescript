import { rgb, type Frame } from "@embedts/sdk/display";
import { angle, roundSigned } from "../theme";
import { caption, tenth, two } from "./panel-kit";

const black = rgb("#09090b"),
  amber = rgb("#ffbc39"),
  danger = rgb("#ff382c");
const masks: number[] = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111, 0];
function digit(ctx: Frame, x: number, n: number): void {
  let mask = masks[n]!;
  for (let j = 0; j < 7; j++) {
    const c = mask % 2 === 1 ? rgb("#fffde9") : rgb("#211b1c");
    mask = Math.floor(mask / 2);
    if (j === 0 || j === 3 || j === 6) {
      ctx.fillRoundRect(
        x + (j === 0 ? 5 : j === 6 ? 4 : 3),
        j === 0 ? 74 : j === 6 ? 95 : 116,
        21,
        5,
        2,
        c,
      );
    } else {
      const lower = j === 2 || j === 4;
      ctx.fillRoundRect(x + (j < 3 ? 23 : 0) + (lower ? 0 : 2), lower ? 99 : 78, 5, 18, 2, c);
    }
  }
}
function theta(i: number): number {
  return (140 + 5.91 * Math.floor(i / 2) + (i % 2) * 4.25) * 0.01745329252;
}
const dx: number[] = Array.from(
  { length: 180 },
  (_, i) => 160 + roundSigned(Math.cos(theta(i % 90)) * (i < 90 ? 57 : 64)),
);
const dy: number[] = Array.from(
  { length: 180 },
  (_, i) => 99 + roundSigned(Math.sin(theta(i % 90)) * (i < 90 ? 57 : 64)),
);

function cluster(ctx: Frame, a: number, speed: number, hot: number, accent: number, bad: boolean): void {
  ctx.line(160, 15, 232, 56, hot);
  ctx.line(232, 56, 232, 143, hot);
  ctx.line(232, 143, 160, 184, hot);
  ctx.line(160, 184, 88, 143, hot);
  ctx.line(88, 143, 88, 56, hot);
  ctx.line(88, 56, 160, 15, hot);
  const lit = roundSigned(a * 0.45);
  for (let i = 0; i < 45; i++) {
    const k = i * 2;
    let c = accent;
    if (i >= lit) c = rgb("#322013");
    else if (bad) c = hot;
    else if (i > 34) c = danger;
    else if (i > 28) c = amber;
    ctx.fillTriangle(dx[k]!, dy[k]!, dx[k + 1]!, dy[k + 1]!, dx[k + 90]!, dy[k + 90]!, c);
    ctx.fillTriangle(dx[k + 90]!, dy[k + 90]!, dx[k + 1]!, dy[k + 1]!, dx[k + 91]!, dy[k + 91]!, c);
  }
  caption(ctx, 132, 57, bad ? "OVERLOAD" : "VELOCITY", hot);
  digit(ctx, 114, speed >= 100 ? Math.floor(speed / 100) : 10);
  digit(ctx, 147, speed >= 10 ? Math.floor(speed / 10) % 10 : 10);
  digit(ctx, 180, speed % 10);
  caption(ctx, 145, 126, "KM/H", hot);
  ctx.fillRect(140, 143, 40, 16, hot);
  <text
    x={149}
    y={143}
    fontSize={12}
    color={black}
    text={speed === 0 ? " P" : `D ${Math.floor((speed + 35) / 36)}`}
  />;
  caption(ctx, 146, 161, "GEAR", hot);
}

function stripe(ctx: Frame, x: number, y: number, n: number, c: number): void {
  for (let i = 0; i < n; i++) {
    const v = x + i * 7;
    ctx.fillTriangle(v, y, v + 4, y, v + 5, y - 7, c);
    ctx.fillTriangle(v + 4, y, v + 5, y - 7, v + 9, y - 7, c);
  }
}
// Integer triangle wave keeps the diagnostic traces allocation-free on C3.
function wave(i: number): number {
  // A full turn is 256 phase units. Keep the amplitude in [-1, 1].
  const k = (i + 64) % 256;
  return (k < 128 ? k - 64 : 192 - k) / 64;
}
function scope(ctx: Frame, a: number, phase: number, accent: number, hot: number, bad: boolean): void {
  const offset = Math.floor(phase * 40.74366543) % 256;
  for (let i = 0; i < 4; i++) ctx.fillRect(238, 80 + i * 10, 77, 1, rgb("#372022"));
  for (let j = 0; j < 2; j++) {
    let last = 95;
    for (let i = 0; i < 39; i++) {
      const y =
        95 +
        roundSigned(
          (5 + a * 0.076) * wave(i * (11 + j * 2) + offset + j * 81) +
            wave(i * 147 + offset) * (bad ? 4 : 1),
        );
      if (i > 0)
        ctx.line(
          236 + i * 2,
          last,
          238 + i * 2,
          y,
          j === 0 ? accent : bad ? rgb("#ff7962") : rgb("#b783ff"),
        );
      last = y;
    }
  }
  caption(ctx, 238, 119, "A.T. FIELD", hot);
  for (let i = 0; i < 10; i++) {
    const count = roundSigned((a / 18) * (1 + 0.52 * wave(i * 33 + offset)));
    for (let j = 0; j < 7; j++) {
      let color = accent;
      if (j >= count) color = rgb("#322013");
      else if (j > 5) color = danger;
      else if (j > 3) color = hot;
      ctx.fillRect(238 + i * 8, 170 - j * 6, 6, 4, color);
    }
  }
}

function driveMode(thrust: number, alarm: boolean): string {
  if (alarm) return "BERSERK";
  if (thrust >= 83) return "LIMIT";
  return thrust >= 55 ? "INTERNAL" : "STANDBY";
}

function vote(
  ctx: Frame, x: number, name: string, deny: boolean, warn: boolean, accent: number,
): void {
  let color = accent;
  let result = "   OK";
  if (deny) {
    color = black;
    result = "DENY";
  } else if (warn) {
    color = amber;
    result = "WARN";
  }
  ctx.fillRect(x, 200, 101, 23, deny ? danger : color);
  ctx.fillRect(x + 1, 201, 99, 21, deny ? danger : black);
  caption(ctx, x + 5, 206, name, color);
  <text x={x + 57} y={204} fontSize={12} color={color} text={result} />;
}

export function eva(
  ctx: Frame,
  a: number,
  z: number,
  speed: number,
  cs: number,
  ms: number,
  valid: boolean,
): void {
  const bad = a >= 94 || cs === 0;
  const hot = bad ? danger : rgb("#ff791a"),
    accent = bad ? rgb("#ffcf65") : rgb("#a4ff46");
  const sync = 640 + roundSigned(a * 5.1 - Math.abs(z) * 0.22);
  ctx.fillRect(0, 0, 320, 240, black);
  ctx.fillRect(0, 0, 94, 20, hot);
  ctx.fillTriangle(94, 0, 108, 0, 94, 20, hot);
  ctx.fillRect(226, 0, 94, 20, hot);
  ctx.fillTriangle(212, 0, 226, 20, 226, 0, hot);
  <text x={4} y={1} text="EVA" fontSize={16} color={black} />;
  caption(ctx, 43, 5, "UNIT-01", black);
  stripe(ctx, 103, 9, 5, hot);
  stripe(ctx, 180, 9, 5, hot);
  caption(ctx, 149, 1, valid ? "SIM" : "IMU?", hot);
  <text
    x={233}
    y={2}
    fontSize={12}
    color={black}
    text={driveMode(a, bad)}
  />;
  ctx.fillRect(0, 22, 320, 1, rgb("#683417"));
  cluster(ctx, a, speed, hot, accent, bad);
  caption(ctx, 5, 31, "RPM", hot);
  <text x={39} y={30} text={`${850 + a * 76}`} color={amber} fontSize={12} />;
  const unlit = 17 - roundSigned(a * 0.17);
  for (let i = 0; i < 17; i++) {
    let color = accent;
    if (i < unlit) color = rgb("#322013");
    else if (i < 3) color = danger;
    else if (i < 7 || bad) color = hot;
    ctx.fillRect(5, 48 + i * 4, 73 - roundSigned(i * 2.35), 3, color);
  }
  caption(ctx, 5, 118, `BOOST  +${tenth(roundSigned(a * 0.195))}`, hot);
  caption(ctx, 5, 136, "SYNC RATIO", hot);
  <text x={4} y={146} fontSize={18} color={accent} text={`${tenth(sync)}%`} />;
  for (let i = 0; i < 15; i++)
    ctx.fillRect(5 + i * 5, 170, 4, 5, i < sync / 80 ? accent : rgb("#322013"));
  caption(ctx, 238, 24, "ACTIVE LIMIT", hot);
  ctx.fillRect(238, 39, 78, 22, hot);
  ctx.fillRect(239, 40, 76, 20, bad ? hot : rgb("#241510"));
  <text
    x={243}
    y={42}
    fontSize={16}
    color={bad ? black : amber}
    text={`${two(Math.floor(cs / 6000))}:${two(Math.floor(cs / 100) % 60)}.${two(cs % 100)}`}
  />;
  caption(ctx, 238, 64, "HARMONICS", hot);
  scope(ctx, a, ms * (bad ? 0.008 : 0.003), accent, hot, bad);
  caption(ctx, 5, 184, `CORE ${tenth(460 + roundSigned(a * 4.9))}°`, hot);
  caption(ctx, 244, 184, `ROLL ${angle(z)}`, amber);
  for (let i = 0; i < 17; i++) ctx.fillRect(89 + 9 * i, 183, 1, i % 4 === 0 ? 6 : 3, hot);
  const cursor = 160 + roundSigned(z * 0.15);
  ctx.fillTriangle(cursor, 191, cursor - 4, 182, cursor + 4, 182, accent);
  const highThrust = a >= 83;
  const highRoll = Math.abs(z) > 320;
  vote(ctx, 4, "MEL-1", bad, highThrust, accent);
  vote(ctx, 109, "BAL-2", bad, highThrust, accent);
  vote(ctx, 214, "CAS-3", false, bad || highRoll, accent);
  stripe(ctx, 2, 236, 10, hot);
  stripe(ctx, 245, 236, 10, hot);
  const verdict = highThrust || highRoll ? "MAGI / REVIEW" : "MAGI / AGREE";
  caption(ctx, 108, 226, bad ? "EMERGENCY / CUT" : verdict, hot);
}
