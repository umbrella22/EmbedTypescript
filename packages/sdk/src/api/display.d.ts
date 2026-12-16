/// <reference path="./jsx.d.ts" />
/** A single RGB565 drawing surface owned by the foreground app. */
export interface Info {
  width: number;
  height: number;
  bpp: number;
  framebuffer_count: number;
}
/** String colors must be inline literals; use rgb("#abc") for reusable numeric palettes. */
export type Color = number | `#${string}` | `rgb(${string})`;
export interface TextOptions {
  fontSize?: number;
  color?: Color;
}
export function rgb(hex: Color): number;
export function open(): Screen;
export class Screen {
  private constructor();
  info(): Info;
  /** Omit clear to preserve the current frame. */
  begin(clear?: Color): void;
  /** Submit the open frame, or own a complete <scene> (no preceding begin).
   * Returns false if there was nothing to publish. */
  present(scene?: JSX.Element): Promise<boolean>;
  close(): void;
  fillRect(x: number, y: number, w: number, h: number, color: Color): void;
  rect(x: number, y: number, w: number, h: number, color: Color): void;
  line(x0: number, y0: number, x1: number, y1: number, color: Color): void;
  /** Ring buffer, oldest sample first. y = center - floor(clamp(sample * scale, -limit, limit)).
   * 2..4096 samples. Integer coordinates, step and vertical extent must fit signed 16 bits. */
  waveform(x: number, center: number, step: number, limit: number, samples: number[], cursor: number, scale: number, color: Color): void;
  fillCircle(x: number, y: number, r: number, color: Color): void;
  circle(x: number, y: number, r: number, color: Color): void;
  fillRoundRect(x: number, y: number, w: number, h: number, r: number, color: Color): void;
  roundRect(x: number, y: number, w: number, h: number, r: number, color: Color): void;
  fillTriangle(x0: number, y0: number, x1: number, y1: number, x2: number, y2: number, color: Color): void;
  text(x: number, y: number, text: string, options?: TextOptions): void;
}
