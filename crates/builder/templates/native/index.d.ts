/** Last completed sample, in degrees Celsius. No physical I/O in the demo. */
export function sample(): Promise<{ valid: boolean; celsius: number }>;
/** Record a classification, not a hardware control command. */
export function note(warm: boolean): Promise<void>;
