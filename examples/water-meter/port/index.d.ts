/** One provisioned meter, one counter epoch. Both totals are in whole litres. */
export function read(): Promise<{ total: number; checkpoint: number }>;

/** Append the interval and advance checkpoint atomically, or change neither. */
export function enqueue(from: number, to: number, litres: number): Promise<boolean>;
