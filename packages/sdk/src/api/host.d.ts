/** Low-frequency host operations. Use @embedts/sdk/device for input. */
export function emit(value: number): void;
export function request(operation: string, args: string): Promise<unknown>;
export function requestVoid(operation: string, args: string): Promise<void>;
export function sleep(milliseconds: number): Promise<void>;
export function nowMs(): number;

/** A failed typed extension call. Codes come only from a structured host reply. */
export interface ServiceFailure {
  operation: string;
  kind: "host" | "decode";
  message: string;
  code?: number;
}
export interface ServiceStatus {
  ok: boolean;
  error?: ServiceFailure;
}
export interface ServiceResult<T> extends ServiceStatus {
  value?: T;
}
/** AOT only: await serviceResult(importedExtension(...)). No retry or concurrent request. */
export function serviceResult(call: Promise<void>): Promise<ServiceStatus>;
export function serviceResult<T>(call: Promise<T>): Promise<ServiceResult<T>>;
