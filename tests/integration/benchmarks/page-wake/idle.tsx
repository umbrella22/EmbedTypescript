import { computed, runPage, signal } from "@embedts/sdk/view";
import { print, sleep } from "@embedts/sdk/system";

// 11 derived, 11 direct and 10 constant slots. The two writes invalidate
// 11 and 22 nodes respectively, with 98 other wakes free of changes.
export async function main(): Promise<void> {
  const x = signal(50);
  const hot = computed(() => x.get() > 55);
  let i = 0;
  await runPage(
    () => <view onMount="enter" onUnmount="exit">
      <column x={0} y={0} width={300} height={448}>
        <label key="k0" text={hot.get() ? "high" : "low"} />
        <label key="k1" text={`${x.get()}`} />
        <label key="k2" text={"fixed"} />
        <label key="k3" text={hot.get() ? "high" : "low"} />
        <label key="k4" text={`${x.get()}`} />
        <label key="k5" text={"fixed"} />
        <label key="k6" text={hot.get() ? "high" : "low"} />
        <label key="k7" text={`${x.get()}`} />
        <label key="k8" text={"fixed"} />
        <label key="k9" text={hot.get() ? "high" : "low"} />
        <label key="k10" text={`${x.get()}`} />
        <label key="k11" text={"fixed"} />
        <label key="k12" text={hot.get() ? "high" : "low"} />
        <label key="k13" text={`${x.get()}`} />
        <label key="k14" text={"fixed"} />
        <label key="k15" text={hot.get() ? "high" : "low"} />
        <label key="k16" text={`${x.get()}`} />
        <label key="k17" text={"fixed"} />
        <label key="k18" text={hot.get() ? "high" : "low"} />
        <label key="k19" text={`${x.get()}`} />
        <label key="k20" text={"fixed"} />
        <label key="k21" text={hot.get() ? "high" : "low"} />
        <label key="k22" text={`${x.get()}`} />
        <label key="k23" text={"fixed"} />
        <label key="k24" text={hot.get() ? "high" : "low"} />
        <label key="k25" text={`${x.get()}`} />
        <label key="k26" text={"fixed"} />
        <label key="k27" text={hot.get() ? "high" : "low"} />
        <label key="k28" text={`${x.get()}`} />
        <label key="k29" text={"fixed"} />
        <label key="k30" text={hot.get() ? "high" : "low"} />
        <label key="k31" text={`${x.get()}`} />
      </column>
    </view>,
    action => { print(action); },
    async () => {
      await sleep(1);
      i++;
      if (i === 32) x.set(51);
      if (i === 64) x.set(56);
      return i <= 100;
    }
  );
}
