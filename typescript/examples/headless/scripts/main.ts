import { nowMs, print, sleep } from "@embedts/sdk/system";
import { buttonPressed, feedback, supports } from "@embedts/sdk/device";

export async function main(): Promise<void> {
  const start = nowMs();
  await sleep(25);
  const pressed = await buttonPressed(0);
  if (pressed && await supports("output.feedback", 1)) await feedback();
  print(`elapsed=${nowMs() - start} pressed=${pressed}`);
}
