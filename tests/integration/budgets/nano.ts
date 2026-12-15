import { sleep } from "@embedts/sdk/system";

// No strings, containers, display or device services in the application loop.
export async function main(): Promise<void> {
  for (let tick = 0; tick < 32; tick++) await sleep(20);
}
