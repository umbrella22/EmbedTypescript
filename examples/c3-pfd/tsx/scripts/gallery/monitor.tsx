import { rgb, type Frame } from "@embedts/sdk/display";
import { white, red, gold, muted, roundSigned } from "../theme";
import { caption, han, disc } from "./panel-kit";

const black = rgb("#030a0c"),
  green = rgb("#52ec95"),
  cyan = rgb("#49caff"),
  purple = rgb("#cb9ef6");
function state(i: number): number {
  const n = i % 1092;
  if (n < 588 || n >= 966) return 1;
  return n < 840 ? 2 : 3;
}
// 42 samples per second. Keep phase continuous through both rate changes.
function phase(i: number): number {
  const n = i % 1092;
  return (
    ((74 * i + 58 * (252 * Math.floor(i / 1092) + Math.min(252, Math.max(0, n - 588)))) % 2520) / 2520
  );
}
function cardiac(p: number): number {
  if (p > 0.1 && p < 0.21) return 3 * Math.sin((p - 0.1) * 28.56);
  if (p >= 0.26 && p < 0.3) return -4;
  if (p >= 0.3 && p < 0.36) return 22 - 650 * Math.abs(p - 0.33);
  if (p >= 0.36 && p < 0.42) return -7;
  if (p >= 0.54 && p < 0.72) return 6 * Math.sin((p - 0.54) * 17.45);
  return 0;
}
const wave: number[] = Array.from({ length: 128 }, (_, i) => roundSigned(cardiac(i / 128)));
const pulse: number[] = Array.from({ length: 128 }, (_, i) =>
  roundSigned(11 * Math.sin(i * 0.049087 - 0.95) + 4 * Math.sin(i * 0.098175 - 2.5)),
);
const breath: number[] = Array.from({ length: 158 }, (_, i) => roundSigned(10 * Math.sin(i * 0.039767)));
function traces(ctx: Frame, ticks: number, mode: number): void {
  const position = ticks + 1092,
    head = position % 158;
  let a = 0,
    b = 0,
    c = 0,
    off = false,
    ecg = 0,
    spo = 0,
    resp = 0,
    missing = false;
  for (let i = 0; i < 158; i += 2) {
    const sample = position - head + i - (i > head ? 158 : 0);
    const p = mode === 0 ? phase(sample) : ((sample * (mode === 2 ? 132 : 74)) % 2520) / 2520;
    const j = Math.floor(128 * p);
    const u = 76 - wave[j]!,
      v = 140 - pulse[j]!,
      w = 204 - breath[sample % 158]!;
    const gap = (i + 158 - head) % 158 < 10;
    const lost = (mode === 0 ? state(sample) : mode) === 3;
    if (i > 0) {
      ctx.line(6 + i, a, 8 + i, u, gap || lost || off ? black : green);
      ctx.line(6 + i, b, 8 + i, v, gap ? black : cyan);
      ctx.line(6 + i, c, 8 + i, w, gap ? black : purple);
    }
    if (i === head - (head % 2)) {
      ecg = u;
      spo = v;
      resp = w;
      missing = lost;
    }
    a = u;
    b = v;
    c = w;
    off = lost;
  }
  const point = 8 + head - (head % 2);
  if (!missing) disc(ctx, point, ecg, 2, green);
  disc(ctx, point, spo, 2, cyan);
  disc(ctx, point, resp, 2, purple);
}

function channel(
  ctx: Frame, y: number, trace: string, metric: string, value: string,
  unit: string, color: number, alarm: boolean,
): void {
  caption(ctx, 8, y, trace, color);
  caption(ctx, 201, y, metric, color);
  <text x={alarm ? 175 : 191} y={y + 12} fontSize={28} color={alarm ? red : color} text={value} />;
  caption(ctx, 206, y + 45, unit, color);
  ctx.fillRect(8, y + 60, 224, 1, rgb("#1d303c"));
}

export function monitor(ctx: Frame, ticks: number, mode: number, measuring: boolean): void {
  const event = mode === 0 ? state(ticks) : mode,
    alarm = event === 2;
  ctx.fillRect(0, 0, 240, 320, black);
  han(ctx, 9, 4, "床位", white);
  caption(ctx, 42, 8, "04", white);
  let status = "SIM        II";
  let message = "模拟波形同步";
  let heartRate = "74";
  let color = green;
  let background = rgb("#16392e");
  switch (event) {
    case 2:
      status = "SIM   HR HIGH";
      message = "模拟心率升高";
      heartRate = "132";
      color = red;
      background = rgb("#a92c26");
      break;
    case 3:
      status = "SIM LEAD OFF";
      message = "模拟导联脱落";
      heartRate = "--";
      color = gold;
      background = rgb("#81501a");
      break;
  }
  caption(ctx, 143, 8, status, color);
  traces(ctx, ticks, mode);
  channel(ctx, 35, "II   ECG", "HR", heartRate, "bpm", green, alarm);
  channel(ctx, 99, "PLETH", "SpO2", "98", "%", cyan, false);
  channel(ctx, 163, "RESP", "RR", "16", "rpm", purple, false);
  caption(ctx, 9, 232, "NIBP     mmHg", gold);
  <text x={9} y={248} fontSize={28} color={white} text={measuring ? "..." : "118/76"} />;
  caption(ctx, 123, 263, measuring ? "BUSY" : "(90)", gold);
  caption(ctx, 194, 232, "TEMP", muted);
  <text x={180} y={252} fontSize={18} color={white} text="36.6°" />;
  ctx.fillRoundRect(8, 288, 224, 25, 3, background);
  han(ctx, 78, 292, message, white);
}
