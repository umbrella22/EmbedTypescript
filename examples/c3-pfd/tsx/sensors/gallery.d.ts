/** Page and block step, host clock, replay flag and logical contact.
 * A released or unavailable contact reports (-1,-1). */
export function current(): Promise<{
  page: number; step: number; demo: boolean; ms: number; x: number; y: number;
}>;
