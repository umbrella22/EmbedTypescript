import { print, sleep } from "@embedts/sdk/system";
import { readBattery } from "@embedts/sdk/device";
import { signal, computed, runPage } from "@embedts/sdk/view";

export async function main(): Promise<void> {
  const level = signal(50);
  const live = signal(true);
  const percent = signal(0);
  const valid = signal(false);
  const caption = computed(() => valid.get() ? `Battery  ${percent.get()}%` : "Battery  --");
  const mode = computed(() => live.get() ? "Live" : "Hold");
  let ticks = 0;
  let samples = 0;
  await runPage(
    () => <view onMount="mount" onUnmount="release"
      theme={{ color: "#f5f8ff", accent: "#45d1b6", font: "title", radius: 10, gap: 12 }}>
      <image key="mark" x={48} y={48} width={40} height={40}
        src="#142335 #45d1b6 #142335; #45d1b6 #fff #45d1b6; #142335 #45d1b6 #142335" />
      <label key="title" text="Bloom" x={104} y={52} width={200} height={40} />
      <icon key="sign" glyph="+" x={408} y={52} width={32} height={40} />
      <column x={48} y={118} width={384} height={80}>
        <label key="status" text={caption.get()} />
        <progress key="battery" value={percent.get()} />
      </column>
      <label key="mode" text={mode.get()} x={48} y={232} width={160} height={48} />
      <switch key="live" checked={live.get()} onChange="live" x={340} y={222} width={92} height={46} />
      <label key="target" text={`Target  ${level.get()}%`} x={48} y={314} width={290} height={40} />
      <slider key="level" value={level.get()} onChange="level" x={60} y={384} width={360} height={18} />
    </view>,
    (action, value) => {
      if (action === "live") live.set(value === 1);
      else if (action === "level") level.set(value);
      else print(`meter ${action} samples=${samples} ticks=${ticks}`);
    },
    async () => {
      await sleep(40);
      ticks++;
      if (live.get() && ticks % 10 === 1) {
        const b = await readBattery();
        valid.set(b.valid);
        percent.set(b.valid ? b.percent : 0);
        samples++;
      }
      return ticks < 100;
    },
  );
}
