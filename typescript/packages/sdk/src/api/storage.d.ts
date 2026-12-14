/** Relative data paths; asset: paths read files from the installed package only. */
export function exists(path: string): Promise<boolean>;
export function readText(path: string): Promise<string>;
export function writeText(path: string, text: string): Promise<void>;
