export function read(channel: string, scale: number): Promise<{ label: string; value: number }>;
export function mark(enabled: boolean): Promise<boolean>;
