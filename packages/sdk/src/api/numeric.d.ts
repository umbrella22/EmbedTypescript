declare const f32Brand: unique symbol;
declare const u32Brand: unique symbol;
declare const f32BufferBrand: unique symbol;

export interface F32 {
  readonly [f32Brand]: true;
}

export interface U32 {
  readonly [u32Brand]: true;
}

/** Convert a number to IEEE 754 binary32. */
export function f32(value: number): F32;

export namespace f32 {
  export function toNumber(value: F32): number;
  export function fromU32(value: U32): F32;
  export function add(left: F32, right: F32): F32;
  export function sub(left: F32, right: F32): F32;
  export function mul(left: F32, right: F32): F32;
  export function div(left: F32, right: F32): F32;
  /** Uses Rust f32::max. If one operand is NaN, returns the other operand. */
  export function max(left: F32, right: F32): F32;
}

/** Convert an integral number in 0..=4294967295 to an unsigned integer. */
export function u32(value: number): U32;

export namespace u32 {
  export function toNumber(value: U32): number;
  export function add(left: U32, right: U32): U32;
  export function sub(left: U32, right: U32): U32;
  export function saturatingSub(left: U32, right: U32): U32;
  export function min(left: U32, right: U32): U32;
  export function lt(left: U32, right: U32): boolean;
  export function le(left: U32, right: U32): boolean;
}

/** An appendable, contiguous buffer with checked integer indexing. */
export interface F32Buffer {
  readonly [f32BufferBrand]: true;
  readonly length: U32;
  get(index: U32): F32;
  set(index: U32, value: F32): void;
  push(value: F32): void;
}

/** Allocate an empty buffer with space reserved for capacity elements. */
export function f32Buffer(capacity: U32): F32Buffer;

/** Reserve binary64 storage without filling it. length starts at zero; push can grow it. */
export function numberArray(capacity: U32): number[];
