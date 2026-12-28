import { nowMs, print } from "@embedts/sdk/system";
import { button, mount, pollActions, runPage, signal, unmount } from "@embedts/sdk/view";

export async function main(): Promise<void> {
  const level = signal(30);
  let tick = 0;
  await runPage(
    () => <view onUnmount="exit">
      <column x={0} y={0} width={160} height={120}>
        <slider key="a" value={level.get()} onChange="level" />
        <slider key="b" value={level.get()} onChange="level" />
        <label key="fixed" text="fixed" />
      </column>
    </view>,
    (action, value) => {
      if ("level" === action && value !== 90) level.set(value);
      print(`${action}=${value}`);
    },
    async () => { tick++; return tick < 2; },
  );

  const name = nowMs() === 0 ? "day" : "night";
  const bounds = { x: 0, y: 0, width: 160, height: 40 };
  let saved = "";
  await runPage(
    () => [button("key", "Mode", bounds, name)],
    action => {
      print(`click=${action}`);
      if (action === name) saved = action;
    },
    async () => false,
  );
  print(saved);

  const handle = await mount([button("key", "Mode", bounds, name)]);
  const names = await pollActions(handle);
  await unmount(handle);
  for (const item of names) print(item);
}
