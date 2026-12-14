import { runView } from "@embedts/sdk/view";
import { Counter as Panel } from "./Counter";

export async function main(): Promise<void> {
  let count = 0;
  await runView(
    () => <view><Panel count={count} title="Clicks" /></view>,
    action => { if (action === "inc") count++; },
  );
}
