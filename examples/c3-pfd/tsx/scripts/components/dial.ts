import { Frame, rgb } from "@embedts/sdk/display";
import { white, blue, roundSigned } from "../theme";
const dialX: number[] = Array.from(
  { length: 33 },
  (_, i) =>
    141 + roundSigned(15 * Math.cos(((135 + (270 * i) / 32) * 3.141592653589793) / 180)),
);
const dialY: number[] = Array.from(
  { length: 33 },
  (_, i) =>
    270 + roundSigned(15 * Math.sin(((135 + (270 * i) / 32) * 3.141592653589793) / 180)),
);

export function dial(ctx: Frame, value: number, caption: string): void {
  for (let j = 0; j < 32; j++) {
    const color = j * 100 < 32 * value ? blue : rgb("#31465b");
    ctx.line(dialX[j]!, dialY[j]!, dialX[j + 1]!, dialY[j + 1]!, color);
  }
  ctx.text(134, 264, caption, { fontSize: 10, color: white });
}
