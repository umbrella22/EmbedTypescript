import { readMotion } from "@embedts/sdk/device";
import { print } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  let fresh = 0, dropped = 0, gaps = 0, last = 0;
  for (let i = 0; i < 128; i++) {
    const m = await readMotion(60);
    if (m.fresh) {
      if (fresh > 0 && m.sequence !== last + 1) gaps++;
      fresh++;
      last = m.sequence;
    }
    dropped = m.dropped;
  }
  print(`motion fresh=${fresh} gaps=${gaps} dropped=${dropped}`);
}
