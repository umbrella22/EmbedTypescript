import { print, sleep } from "@embedts/sdk/system";
import { readBattery } from "@embedts/sdk/device";
import { runPage, signal, computed } from "@embedts/sdk/view";

export async function main(): Promise<void> {
  const count = signal(0);
  const percent = signal(0);
  const online = signal(false);
  const unit = signal("?");
  const twice = computed(() => count.get() * 2);
  const total = computed(() => `${twice.get()}/${twice.get()}`);
  const battery = computed(() => online.get() ? `${percent.get()}${unit.get()}` : "--");
  let ticks = 0;
  // Unknown side effects: this must not be cached or skipped.
  const probe = computed(() => { print(`tick:${ticks}`); return "probe"; });
  await runPage(
    () => <view onMount="start" onUnmount="end">
      <column x={16} y={20} width={280} height={310} gap={8}>
        <label key="total" text={total.get()} />
        <label key="power" text={battery.get()} />
        <button key="plus" text="+1" onClick="inc" />
        <label key="clock" text={probe.get()} />
      </column>
    </view>,
    action => {
      if (action === "inc") count.set(count.get() + 1);
      else print(action);
    },
    async () => {
      await sleep(20);
      ticks++;
      if (ticks === 2 || ticks === 3) {
        const data = await readBattery();
        percent.set(data.percent);
        online.set(data.valid);
        unit.set("%");
      }
      if (ticks === 4) count.set(3);
      return ticks < 5;
    },
  );
}
