import { signal, computed, runPage } from "@embedts/sdk/view";
import { sleep } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  const count = signal(0);
  const twice = computed(() => count.get() * 2);
  await runPage(
    () => <view theme={{ accent: "#147d73", radius: 14, font: "title" }}>
      <label key="title" text="EmbedTS" x={48} y={92} width={320} height={48} />
      <label key="value" text={`Count ${count.get()} / Double ${twice.get()}`}
        x={48} y={162} width={380} height={56} />
      <button key="add" text="Add" onClick="add" x={48} y={252} width={180} height={72} />
      <button key="reset" text="Reset" onClick="reset" x={252} y={252} width={180} height={72} />
    </view>,
    action => {
      if (action === "add") count.set(count.get() + 1);
      if (action === "reset") count.set(0);
    },
    async () => { await sleep(16); return true; },
  );
}
