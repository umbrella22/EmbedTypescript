// Synthetic snapshots only. No sensor access, actuator or display required.
import { print } from "@embedts/sdk/system";

interface Sample { axes: { x: number; y: number }; valid: boolean; meta?: { gain: number } }

export function main(): void {
  let reads = 0;
  function sample(): Sample {
    reads++;
    return { axes: { x: reads, y: -reads }, valid: reads !== 2 };
  }
  function delta({ axes: { x, y } }: Sample, scale = 1): number {
    return (x - y) * scale;
  }
  const { axes: { x, y: offset }, valid } = sample();
  const snapshots = [sample(), sample()];
  const history: number[] = [0, 0];
  let count = 0;
  let processed = 0;
  for (let { axes: { x: value }, valid: fresh } of snapshots) {
    try {
      if (!fresh) throw new Error("stale");
      value -= offset;
      history[count++] = value;
    } catch (e) {
      if (e instanceof Error) print(e.message);
      continue;
    } finally {
      processed++;
    }
  }
  const deltas = snapshots.map(({ axes: { x, y } }) => x - y);
  const [first = 0] = history;
  const gain = snapshots[1]?.meta?.gain ?? 1;
  print(`snapshot ${reads} ${x} ${valid} ${count} ${first} ${delta(snapshots[1]!, gain)} ${deltas[1]!} ${processed}`);
}
