import { print, sleep } from "@embedts/sdk/system";
import { signal, computed, runPage } from "@embedts/sdk/view";

export async function main(): Promise<void> {
  const battery = signal(100);
  const level = computed(() => {
    if (battery.get() >= 80) return "充足";
    if (battery.get() >= 30) return "正常";
    return "低电量";
  });
  const low = computed(() => battery.get() < 30);
  const bucket = computed(() => low.get() ? 1 : 0);
  const probe = computed(() => {
    if (battery.get() >= 30) return false;
    print("low");
    return true;
  });
  let i = 0;
  await runPage(
    () => <view>
      <column x={4} y={4} width={300} height={300}>
        <label key="level" text={level.get()} />
        <label key="mixed" text={`${level.get()} · ${battery.get()}%`} />
        <label key="shared" text={`档位：${level.get()}`} />
        <label key="low" text={low.get() ? "!" : "-"} />
        <label key="bucket" text={`${bucket.get()}`} />
        <label key="probe" text={probe.get() ? "!" : "-"} />
      </column>
    </view>,
    action => {},
    async () => {
      await sleep(16);
      i++;
      if (i === 1) battery.set(99);
      if (i === 2) battery.set(98);
      if (i === 3) battery.set(97);
      if (i === 4) battery.set(80);
      if (i === 5) battery.set(79);
      if (i === 6) battery.set(78);
      if (i === 7) battery.set(77);
      if (i === 8) battery.set(30);
      if (i === 9) battery.set(29);
      if (i === 10) battery.set(29); // Same value: no new input version.
      return i <= 10;
    },
  );
}
