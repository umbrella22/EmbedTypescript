import type { Frame } from "@embedts/sdk/display";
import { roundSigned } from "../theme";

export function limit(n: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, roundSigned(n)));
}
export function tenth(n: number): string {
  const v = Math.abs(n);
  return `${n < 0 ? "-" : ""}${Math.floor(v / 10)}.${v % 10}`;
}
export function two(v: number): string {
  return `${v < 10 ? "0" : ""}${v}`;
}
export function disc(ctx: Frame, x: number, y: number, r: number, c: number): void {
  ctx.fillRoundRect(x - r, y - r, r * 2, r * 2, r, c);
}
export function caption(ctx: Frame, x: number, y: number, text: string, color: number): void {
  <text x={x} y={y} fontSize={10} color={color} text={text} />;
}
export function han(ctx: Frame, x: number, y: number, text: string, color: number): void {
  <text x={x} y={y} fontSize={14} color={color} text={text} />;
}
