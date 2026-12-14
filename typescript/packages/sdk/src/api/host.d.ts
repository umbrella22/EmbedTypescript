/** Low-frequency host operations. Use @embedts/sdk/device for input. */
export function emit(value: number): void;
export function request(operation: string, args: string): Promise<unknown>;
export function requestVoid(operation: string, args: string): Promise<void>;
export function sleep(milliseconds: number): Promise<void>;
export function nowMs(): number;
