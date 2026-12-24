import { rgb } from "@embedts/sdk/display";

export const white = rgb("#f4f8ff"),
  green = rgb("#22e088"),
  gold = rgb("#f8cc00");
export const blue = rgb("#30c8f8"),
  red = rgb("#f84848"),
  muted = rgb("#91aaca");
export const bg = rgb("#080e17"),
  card = rgb("#111f31"),
  ink = rgb("#04080d");
export function roundSigned(x: number): number {
  return x < 0 ? -Math.floor(-x + 0.5) : Math.floor(x + 0.5);
}
export function angle(x: number): string {
  return `${x < 0 ? "-" : "+"}${Math.floor(Math.abs(x) / 10)}.${Math.abs(x) % 10}°`;
}
