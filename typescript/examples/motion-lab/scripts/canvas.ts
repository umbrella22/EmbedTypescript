import { rgb, Screen } from "@dango/sdk/display";
import { at } from "@dango/sdk/game";

const ink = rgb(0xdceef5);
const accent = rgb(0x7ce8c0);
const muted = rgb(0x1a3342);

// Buttons share geometry and hit testing. A drag between controls is not a tap.
export function hit(x: number, y: number): number {
  if (x < 72 || x >= 408 || y < 316 || y >= 412) return -1;
  if ((x - 72) % 112 >= 106 || (y - 316) % 50 >= 46) return -1;
  return Math.floor((x - 72) / 112) + 3 * Math.floor((y - 316) / 50);
}

export function button(s: Screen, index: number, title: string, active: boolean): void {
  const x = 72 + (index % 3) * 112;
  const y = 316 + Math.floor(index / 3) * 50;
  s.fillRoundRect(x, y, 106, 46, 9, active ? accent : muted);
  s.text(x + 16, y + 13, title, { fontSize: 18, color: active ? muted : ink });
}

function ordinate(value: number, scale: number): number {
  return 201 - Math.floor(Math.max(-68, Math.min(68, value * scale)));
}

// The write cursor points to the oldest of 64 points. Saturate instead of
// drawing outside the chart's damage rectangle on an out-of-range sample.
export function trace(s: Screen, points: number[], cursor: number, scale: number, color: number): void {
  let y = ordinate(at(points, cursor), scale);
  for (let i = 1; i < 64; i++) {
    const next = ordinate(at(points, (cursor + i) % 64), scale);
    s.line(77 + 5 * i, y, 82 + 5 * i, next, color);
    y = next;
  }
}
