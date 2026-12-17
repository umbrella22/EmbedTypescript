import { read, enqueue } from "@example/water/meter";
import { print } from "@embedts/sdk/system";

function valid(total: number): boolean {
  return total >= 0 && total <= 4294967295 && total % 1 === 0;
}

// Run once per host wake. The host owns the counter and checkpoint across STOP.
export async function main(): Promise<void> {
  const sample = await read();
  const from = sample.checkpoint;
  const to = sample.total;
  if (!valid(from) || !valid(to)) throw new Error("invalid counter");
  if (to < from) throw new Error("counter moved backwards");
  if (to === from) return;

  const litres = to - from;
  if (await enqueue(from, to, litres)) {
    print(`queued ${litres} L`);
  } else {
    print("retry next wake");
  }
}
