import { nowMs, print, sleep } from "@embedts/sdk/system";
import { readBattery, supports } from "@embedts/sdk/device";

// No surface, storage or user data. Each interval includes service latency.
export async function main(): Promise<void> {
  const rounds = 180;
  const period = 10000;
  const start = nowMs();
  if (!await supports("power.battery", 1)) throw new Error("battery unavailable");
  if (await supports("power.battery", 2)) throw new Error("unexpected v2");
  let last = nowMs();
  let maxGap = 0;
  let late = 0;
  let valid = 0;
  print("monitor start");
  for (let i = 1; i <= rounds; i++) {
    await sleep(period);
    const b = await readBattery();
    if (b.valid) {
      if (!(b.percent >= 0 && b.percent <= 100)) throw new Error("bad percent");
      valid++;
    }
    const now = nowMs();
    const gap = now - last;
    if (gap > maxGap) maxGap = gap;
    if (gap > period + 100) late++;
    last = now;
    if (i % 30 === 0 || i === rounds) {
      print(`monitor n=${i} ms=${now - start} valid=${valid} late=${late} maxGap=${maxGap}`);
    }
  }
}
