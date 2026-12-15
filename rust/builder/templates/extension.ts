import { read, mark } from "@example/meter/io";
import { supports } from "@embedts/sdk/device";
import { print } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  const reading = await read("axis", 2);
  if (await supports("meter.mark", 2)) await mark(true);
  print(`${reading.label}=${reading.value}`);
}
