/** A single RGB565 drawing surface owned by the foreground app. */
export interface Info {
  width: number;
  height: number;
  bpp: number;
  framebuffer_count: number;
}
export interface TextOptions {
  fontSize?: number;
  color?: number;
}
export function rgb(hex: number): number;
export function open(): Screen;
export class Screen {
  private constructor();
  info(): Info;
  /** Omit clear to preserve the current frame. */
  begin(clear?: number): void;
  present(): Promise<boolean>;
  close(): void;
  fillRect(x: number, y: number, w: number, h: number, color: number): void;
  rect(x: number, y: number, w: number, h: number, color: number): void;
  line(x0: number, y0: number, x1: number, y1: number, color: number): void;
  fillCircle(x: number, y: number, r: number, color: number): void;
  circle(x: number, y: number, r: number, color: number): void;
  fillRoundRect(x: number, y: number, w: number, h: number, r: number, color: number): void;
  roundRect(x: number, y: number, w: number, h: number, r: number, color: number): void;
  fillTriangle(x0: number, y0: number, x1: number, y1: number, x2: number, y2: number, color: number): void;
  text(x: number, y: number, text: string, options?: TextOptions): void;
}
