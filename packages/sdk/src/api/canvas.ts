/** Immediate-mode components. The caller owns begin/present and invalidation. */
import type { Screen } from "./display.js";
import type { Touch } from "./device.js";

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

function valid(r: Rect): void {
  if (!(r.width >= 1 && r.height >= 1) || r.x !== Math.floor(r.x) || r.y !== Math.floor(r.y) ||
      r.width !== Math.floor(r.width) || r.height !== Math.floor(r.height)) {
    throw new Error("canvas requires an integer rectangle with positive size");
  }
}

/** Return a cell inside the parent. Remainder pixels go to the last cells. */
export function cell(r: Rect, columns: number, rows: number, index: number, gap: number): Rect {
  valid(r);
  if (!(columns >= 1 && rows >= 1 && index >= 0 && index < columns * rows && gap >= 0) ||
      columns !== Math.floor(columns) || rows !== Math.floor(rows) ||
      index !== Math.floor(index) || gap !== Math.floor(gap)) throw new Error("invalid canvas grid");
  const width = r.width - (columns - 1) * gap;
  const height = r.height - (rows - 1) * gap;
  if (width < columns || height < rows) throw new Error("canvas grid does not fit");
  const col = index % columns;
  const row = Math.floor(index / columns);
  const x = Math.floor(width * col / columns);
  const y = Math.floor(height * row / rows);
  return {
    x: r.x + x + col * gap, y: r.y + y + row * gap,
    width: Math.floor(width * (col + 1) / columns) - x,
    height: Math.floor(height * (row + 1) / rows) - y,
  };
}

export function contains(r: Rect, x: number, y: number): boolean {
  return x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
}

/** Pass the last observed release count and update it once per input packet. */
export function tapped(r: Rect, touch: Touch, previousReleases: number): boolean {
  return touch.releases !== previousReleases && contains(r, touch.startX, touch.startY) &&
    contains(r, touch.endX, touch.endY);
}

export function meter(s: Screen, r: Rect, fraction: number, track: number, fill: number): void {
  valid(r);
  const width = Math.floor(Math.max(0, Math.min(1, fraction)) * r.width);
  s.fillRect(r.x, r.y, r.width, r.height, track);
  if (width > 0) s.fillRect(r.x, r.y, width, r.height, fill);
}

/** Equally spaced chronological values, saturated to the supplied bounds. */
export function waveform(s: Screen, r: Rect, values: number[], lo: number, hi: number, color: number): void {
  valid(r);
  if (!(hi > lo)) throw new Error("invalid waveform range");
  if (values.length < 2) return;
  let i = 0, lastX = r.x, lastY = r.y;
  for (const v of values) {
    const x = r.x + Math.floor(i * (r.width - 1) / (values.length - 1));
    const fraction = Math.max(0, Math.min(1, (v - lo) / (hi - lo)));
    const y = r.y + r.height - 1 - Math.floor(fraction * (r.height - 1));
    if (i > 0) s.line(lastX, lastY, x, y, color);
    lastX = x; lastY = y; i++;
  }
}
