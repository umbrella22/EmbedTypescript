import { read as sample, mark } from "@fixture/meter/io";
import { supports } from "@embedts/sdk/device";
import { print } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  const reading = await sample("axis\"X", 2);
  if (await supports("meter.mark", 2)) await mark(true);
  print(`${reading.label}=${reading.value}`);
}
