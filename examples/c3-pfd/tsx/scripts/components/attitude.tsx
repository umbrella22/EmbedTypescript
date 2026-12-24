import { Frame, rgb } from "@embedts/sdk/display";
import { white, green, gold, red, ink, roundSigned } from "../theme";
function px(
  x: number,
  y: number,
  sn: number,
  cs: number,
  base: number,
): number {
  return 120 + roundSigned(x * cs + (y + base) * sn);
}
function py(
  x: number,
  y: number,
  sn: number,
  cs: number,
  base: number,
): number {
  return 114 + roundSigned((y + base) * cs - x * sn);
}
// These points depend only on the design, never on the current attitude.
const arcX: number[] = Array.from(
  { length: 25 },
  (_, i) => 120 + roundSigned(66 * Math.sin(((i - 12) * 5 * 3.141592653589793) / 180)),
);
const arcY: number[] = Array.from(
  { length: 25 },
  (_, i) => 104 - roundSigned(66 * Math.cos(((i - 12) * 5 * 3.141592653589793) / 180)),
);
const markX: number[] = Array.from(
  { length: 25 },
  (_, i) =>
    120 +
    roundSigned(
      (i % 6 === 0 ? 59 : 62) *
      Math.sin(((i - 12) * 5 * 3.141592653589793) / 180),
    ),
);
const markY: number[] = Array.from(
  { length: 25 },
  (_, i) =>
    104 -
    roundSigned(
      (i % 6 === 0 ? 59 : 62) *
      Math.cos(((i - 12) * 5 * 3.141592653589793) / 180),
    ),
);
export function horizon(
  ctx: Frame,
  roll: number,
  pitch: number,
  slip: number,
  vec: boolean,
  warn: boolean,
  i: number,
): void {
  const rad = 3.141592653589793 / 180,
    a = roll * rad,
    sn = Math.sin(a),
    cs = Math.cos(a),
    base = pitch * 2.45;
  const lc = vec ? green : white;
  <rect
    x={42}
    y={28}
    width={156}
    height={172}
    fill={vec ? rgb("#05090e") : rgb("#146cc4")}
  />;
  const x = px(-360, 0, sn, cs, base),
    y = py(-360, 0, sn, cs, base),
    u = px(360, 0, sn, cs, base),
    v = py(360, 0, sn, cs, base);
  if (!vec)
    ctx.fillTriangle(
      x,
      y,
      u,
      v,
      px(0, 420, sn, cs, base),
      py(0, 420, sn, cs, base),
      "#854c1e",
    );
  ctx.line(x, y, u, v, lc);
  ctx.line(x, y + 1, u, v + 1, lc);
  for (let d = -6; d <= 6; d++) {
    if (d === 0) continue;
    const major = d % 2 === 0,
      half = major ? 24 : 11,
      ly = -12.25 * d;
    const x0 = px(-half, ly, sn, cs, base),
      y0 = py(-half, ly, sn, cs, base),
      x1 = px(half, ly, sn, cs, base),
      y1 = py(half, ly, sn, cs, base);
    if (Math.min(y0, y1) < 55 || Math.max(y0, y1) > 171) continue;
    if (d > 0) ctx.line(x0, y0, x1, y1, lc);
    else
      for (let j = -half; j < half; j += 7) {
        const l = Math.min(j + 4, half);
        ctx.line(
          px(j, ly, sn, cs, base),
          py(j, ly, sn, cs, base),
          px(l, ly, sn, cs, base),
          py(l, ly, sn, cs, base),
          lc,
        );
      }
    if (major) {
      for (let j = -half; j <= half; j += half * 2) {
        const h = ly + (d > 0 ? 4.5 : -4.5);
        ctx.line(
          px(j, ly, sn, cs, base),
          py(j, ly, sn, cs, base),
          px(j, h, sn, cs, base),
          py(j, h, sn, cs, base),
          lc,
        );
      }
      ctx.text(
        px(34, ly, sn, cs, base) - 6,
        py(34, ly, sn, cs, base) - 6,
        `${Math.abs(d) * 5}`,
        { fontSize: 10, color: lc },
      );
    }
  }
  for (let j = 0; j < 24; j++) {
    ctx.line(
      arcX[j]!,
      arcY[j]!,
      arcX[j + 1]!,
      arcY[j + 1]!,
      vec ? rgb("#1a5a3a") : rgb("#94c6ed"),
    );
  }
  for (let j = -60; j <= 60; j += 5) {
    if (
      j % 30 !== 0 &&
      Math.abs(j) !== 45 &&
      Math.abs(j) !== 10 &&
      Math.abs(j) !== 20
    )
      continue;
    const index = (j + 60) / 5;
    ctx.line(
      arcX[index]!,
      arcY[index]!,
      markX[index]!,
      markY[index]!,
      j === 0 ? gold : Math.abs(j) >= 45 ? red : lc,
    );
  }
  const bx = 120 + roundSigned(57 * sn),
    by = 104 - roundSigned(57 * cs);
  ctx.fillTriangle(
    bx + roundSigned(5 * sn),
    by + roundSigned(-5 * cs),
    bx + roundSigned(-5 * cs - 3 * sn),
    by + roundSigned(-5 * sn + 3 * cs),
    bx + roundSigned(5 * cs - 3 * sn),
    by + roundSigned(5 * sn + 3 * cs),
    gold,
  );
  for (let j = 5; j < 8; j++) {
    ctx.line(
      bx + roundSigned((slip - 5) * cs - j * sn),
      by + roundSigned((slip - 5) * sn + j * cs),
      bx + roundSigned((slip + 5) * cs - j * sn),
      by + roundSigned((slip + 5) * sn + j * cs),
      white,
    );
  }
  for (let b = 1; b >= 0; b--) {
    const c = b === 1 ? ink : gold;
    <rect
      x={86 - b}
      y={113 - b}
      width={23 + 2 * b}
      height={3 + 2 * b}
      fill={c}
    />;
    <rect
      x={131 - b}
      y={113 - b}
      width={23 + 2 * b}
      height={3 + 2 * b}
      fill={c}
    />;
    <rect
      x={106 - b}
      y={113 - b}
      width={3 + 2 * b}
      height={8 + 2 * b}
      fill={c}
    />;
    <rect
      x={131 - b}
      y={113 - b}
      width={3 + 2 * b}
      height={8 + 2 * b}
      fill={c}
    />;
    <rect
      x={117 - b}
      y={111 - b}
      width={6 + 2 * b}
      height={6 + 2 * b}
      fill={c}
    />;
  }
  if (warn && i % 16 < 11) {
    const dir = pitch >= 0 ? 1 : -1;
    for (let j = 0; j < 10; j++) {
      if (j >= 3 && j < 7) continue;
      const y0 = 114 + (j - 52) * dir;
      ctx.line(108, y0, 120, y0 + dir * 10, red);
      ctx.line(120, y0 + dir * 10, 132, y0, red);
    }
  }
}
