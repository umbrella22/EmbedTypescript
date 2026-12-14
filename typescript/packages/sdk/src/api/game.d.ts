/** Portable game intrinsics. Array access is bounds-checked. */
export function at<T>(values: T[], index: number): T;
export function setAt<T>(values: T[], index: number, value: T): void;
export function numberArg(name: string, fallback: number, min?: number, max?: number): number;
export function boolArg(name: string, fallback: boolean): boolean;
export function colorArg(name: string, fallback: number): number;
export class Random {
  constructor(seed: number);
  int(lo: number, hi: number): number;
}
