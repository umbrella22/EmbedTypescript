import { print, sleep } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  for (let i = 1; i <= 3; i++) {
    await sleep(100);
    print(`Tick ${i}`);
  }
}
