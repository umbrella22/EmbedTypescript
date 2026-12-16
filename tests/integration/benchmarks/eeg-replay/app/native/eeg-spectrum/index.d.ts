import type { F32, F32Buffer, U32 } from "@embedts/sdk/numeric";

export function decode_samples(encoded: string, frames: U32): number[];

export function sigma_envelopes(
  input: number[], origin: U32, start: U32, end: U32, through: U32,
): number[];

export function fir_decimate(samples: F32Buffer, taps: F32Buffer): F32Buffer;
export function welch(
  filtered: F32Buffer, hann: F32Buffer, factors: F32Buffer, scale: F32,
): F32Buffer;
