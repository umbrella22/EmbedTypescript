import type { Frame } from "@embedts/sdk/display";
import { gold, blue, muted, card, roundSigned } from "../theme";
function wave(m: number, isRoll: boolean): number {
  if (m < 0) return 256;
  const t = m / 10;
  return (
    256 -
    roundSigned(
      isRoll
        ? (58 * Math.sin(t * 2.2) * 24) / 75
        : (29 * Math.cos(t * 1.8) * 24) / 45,
    )
  );
}
export function chart(ctx: Frame, i: number): void {
  <rect x={5} y={205} width={230} height={84} radius={6} fill={card} />;
  <text x={12} y={211} fontSize={10} color={muted} text="ATTITUDE TRACE" />;
  <text x={135} y={211} fontSize={10} color={blue} text="ROLL" />;
  <text x={184} y={211} fontSize={10} color={gold} text="PITCH" />;
  for (let j = 0; j < 3; j++) ctx.fillRect(12, 239 + j * 17, 216, 1, "#263850");
  const first = Math.floor(i / 2) * 2 - 62;
  let lastRoll = wave(first, true),
    lastPitch = wave(first, false);
  for (let j = 0; j < 31; j++) {
    const m = first + (j + 1) * 2,
      roll = wave(m, true),
      pitch = wave(m, false);
    ctx.line(12 + j * 7, lastRoll, 19 + j * 7, roll, blue);
    ctx.line(12 + j * 7, lastPitch, 19 + j * 7, pitch, gold);
    lastRoll = roll;
    lastPitch = pitch;
  }
}
