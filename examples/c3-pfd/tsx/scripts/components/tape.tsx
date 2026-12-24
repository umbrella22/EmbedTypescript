import { Frame, rgb } from "@embedts/sdk/display";
import { white, green, gold, blue, red, muted, ink, roundSigned } from "../theme";
export function tape(ctx: Frame, right: boolean, val: number, vsi: number, value: string, detail: string): void {
  const x = right ? 198 : 0,
    step = right ? 10 : 5,
    col = val < 25 ? red : white;
  <rect x={x} y={28} width={42} height={172} fill="#0c1624" />;
  <text
    x={x + 3}
    y={33}
    text={right ? "ALT" : "IAS"}
    fontSize={10}
    color={blue}
  />;
  <text
    x={x + 27}
    y={33}
    text={right ? "M" : "KT"}
    fontSize={10}
    color={muted}
  />;
  for (let j = -6; j <= 6; j++) {
    const num = (Math.floor(val / step) + j) * step,
      y = 114 - roundSigned(((num - val) * 11.5) / step);
    if (num < 0 || y < 55 || y > 173) continue;
    const major = num % (step * 2) === 0,
      w = major ? 9 : 5;
    ctx.fillRect(
      right ? x + 1 : x + 41 - w,
      y,
      w,
      1,
      major ? rgb("#c8daf0") : rgb("#4a627d"),
    );
    if (major && Math.abs(y - 114) > 16)
      ctx.text(x + (right ? 11 : num >= 100 ? 9 : 15), y - 6, `${num}`, {
        fontSize: 10,
        color: muted,
      });
  }
  <rect x={x + 1} y={100} width={40} height={28} radius={4} fill={col} />;
  <rect x={x + 2} y={101} width={38} height={26} radius={3} fill={ink} />;
  <text
    x={x + (val >= 100 ? 5 : 10)}
    y={103}
    fontSize={18}
    color={col}
    text={value}
  />;
  if (right) {
    const h = roundSigned(Math.abs(vsi) * 0.52),
      c = vsi >= 0 ? green : gold;
    ctx.fillRect(235, 61, 4, 106, "#24354a");
    if (h > 0) ctx.fillRect(235, vsi >= 0 ? 114 - h : 114, 4, h, c);
    ctx.text(205, 181, detail, { fontSize: 12, color: c });
  } else ctx.text(4, 182, detail, { fontSize: 10, color: muted });
}
