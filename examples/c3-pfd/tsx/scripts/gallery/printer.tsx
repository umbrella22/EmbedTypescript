import { rgb, type Frame } from "@embedts/sdk/display";
import { angle, white, muted, blue, roundSigned } from "../theme";
import { caption, disc, han } from "./panel-kit";
const bg = rgb("#101921"),
  pad = rgb("#233744"),
  orange = rgb("#ff934e"),
  mint = rgb("#53edc8");

function height(i: number, j: number, x: number, y: number): number {
  return 132 + roundSigned((23 * (i + j) - 0.195 * x * (i - j) + 0.185 * y * (i + j)) / 4);
}
function corner(ctx: Frame, x: number, y: number, color: number): void {
  disc(ctx, x, y, 6, color);
  disc(ctx, x, y, 5, bg);
  ctx.line(x - 3, y, x + 4, y, color);
  ctx.line(x, y - 3, x, y + 4, color);
}

function bed(ctx: Frame, x: number, y: number, color: number): void {
  const top = height(-4, -4, x, y),
    right = height(4, -4, x, y);
  const front = height(4, 4, x, y),
    left = height(-4, 4, x, y);
  ctx.fillTriangle(22, left, 120, top, 218, right, pad);
  ctx.fillTriangle(22, left, 120, front, 218, right, pad);
  for (let j = -4; j <= 4; j++) {
    const t = roundSigned(j * 12.25),
      c = j === 0 ? muted : rgb("#48616c");
    ctx.line(71 - t, height(-4, j, x, y), 169 - t, height(4, j, x, y), c);
    ctx.line(169 + t, height(j, -4, x, y), 71 + t, height(j, 4, x, y), c);
  }
  corner(ctx, 22, left, color);
  corner(ctx, 218, right, color);
  corner(ctx, 120, top, color);
  corner(ctx, 120, front, color);
}

const dx: number[] = Array.from({ length: 48 }, (_, i) => Math.cos(i * 0.130899694));
const dy: number[] = Array.from({ length: 48 }, (_, i) => Math.sin(i * 0.130899694));
function modelName(id: number): string {
  switch (id) {
    case 0: return "Gear";
    case 1: return "Rotor";
    default: return "Hex";
  }
}

function radius(i: number, id: number): number {
  switch (id) {
    case 0: return i % 4 < 2 ? 42 : 34;
    case 1: return i % 8 < 4 ? 43 : 27;
    default: return 38;
  }
}
function model(ctx: Frame, id: number, progress: number): void {
  const top = progress === 0 ? 110 : 134 - Math.floor((progress * 24) / 1000);
  let lastX = 0,
    lastY = 0;
  for (let k = 0; k <= 48; k++) {
    const i = k % 48,
      j = id === 2 ? Math.floor(i / 8) * 8 : i;
    const x = 120 + roundSigned(radius(i, id) * dx[j]!);
    const y = roundSigned(radius(i, id) * dy[j]! * 0.49);
    if ((k > 0 && id !== 2) || (k > 0 && k % 8 === 0)) {
      if (k <= 24) {
        ctx.fillTriangle(x, 134 + y, lastX, 134 + lastY, x, top + y, rgb("#c76831"));
        ctx.fillTriangle(lastX, top + lastY, lastX, 134 + lastY, x, top + y, rgb("#c76831"));
      }
      ctx.fillTriangle(120, top, x, top + y, lastX, top + lastY, orange);
    }
    lastX = x;
    lastY = y;
  }
  ctx.fillRoundRect(106, top - 6, 28, 13, 6, pad);
  if (progress > 0 && progress < 1000) {
    const k = Math.floor(progress * 1.152) % 48;
    const x = 120 + roundSigned(dx[k]! * 35),
      y = top + roundSigned(dy[k]! * 17);
    ctx.fillRect(9, 70, 222, 6, rgb("#445560"));
    ctx.fillRect(x - 4, 73, 8, Math.max(1, y - 73), muted);
    ctx.fillRoundRect(x - 12, y - 25, 24, 15, 2, muted);
    ctx.fillTriangle(x - 7, y - 10, x + 7, y - 10, x, y, orange);
  }
}
function printerStatus(
  valid: boolean, flat: boolean, x: number, y: number, progress: number, running: boolean,
): string {
  if (!valid) return "信号中断";
  if (!flat) {
    if (Math.abs(x) > Math.abs(y)) return x > 0 ? "右侧偏高" : "左侧偏高";
    return y > 0 ? "后侧偏高" : "前侧偏高";
  }
  if (progress === 1000) return "打印完成";
  if (progress === 0) return "已水平";
  return running ? "打印中" : "已暂停";
}

export function printer(
  ctx: Frame,
  x: number,
  y: number,
  valid: boolean,
  progress: number,
  running: boolean,
  file: number,
): void {
  const flat = valid && Math.abs(x) <= 2 && Math.abs(y) <= 2;
  const color = flat ? mint : orange;
  const modelId = file % 3;
  ctx.fillRect(0, 0, 240, 320, bg);
  han(ctx, 10, 4, "热床找平", white);
  caption(ctx, 167, 7, "SIM / XYZ", color);
  ctx.fillRect(10, 29, 220, 1, pad);
  han(ctx, 10, 36, printerStatus(valid, flat, x, y, progress, running), white);
  caption(ctx, 126, 40, `${modelName(modelId)}_${file + 1}.gcode`, color);
  bed(ctx, x, y, color);
  if (flat) model(ctx, modelId, progress);
  else {
    disc(ctx, 120, 132, 17, white);
    disc(ctx, 120, 132, 16, pad);
    disc(ctx, 120, 132, 6, muted);
    disc(ctx, 120, 132, 5, pad);
    if (valid) disc(ctx, 120 + roundSigned(x / 2), 132 - roundSigned(y * 0.4), 5, color);
  }
  caption(ctx, 100, 201, "FRONT", muted);
  ctx.fillRoundRect(10, 219, 220, 51, 4, pad);
  for (let i = 0; i < 2; i++) {
    caption(ctx, 20 + 111 * i, 224, i === 0 ? "X  ROLL" : "Y  PITCH", muted);
    <text
      x={18 + 111 * i}
      y={239}
      fontSize={18}
      color={white}
      text={valid ? angle(i === 0 ? x : y) : "--"}
    />;
  }
  if (flat) {
    caption(ctx, 10, 279, `LAYER ${Math.floor(progress * 0.12)}/120`, white);
    caption(ctx, 188, 279, `${Math.floor(progress / 10)}%`, blue);
  } else han(ctx, 10, 276, "让圆点回到中心", white);
  ctx.fillRect(10, 301, 220, 6, pad);
  ctx.fillRect(
    10,
    301,
    Math.max(
      1,
      flat ? Math.floor(progress * 0.22) : Math.floor(Math.max(Math.abs(x), Math.abs(y)) * 3.6),
    ),
    6,
    color,
  );
}
