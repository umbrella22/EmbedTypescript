import { print, sleep } from "@embedts/sdk/system";
import { computed, runPage, signal } from "@embedts/sdk/view";

// A long-lived Inspector playground. No scripted input or board required.
export async function main(): Promise<void> {
  const count = signal(0);
  const step = signal(25);
  const enabled = signal(true);
  const doubled = computed(() => count.get() * 2);
  const total = computed(() => `Count ${count.get()}  /  Double ${doubled.get()}`);
  await runPage(
    () => <view theme={{ color: "#f5f8ff", accent: "#307dce", radius: 12, font: "title" }}>
      <label key="title" x={36} y={34} width={400} height={48} text="EmbedTS" />
      <label key="total" x={36} y={106} width={404} height={48} text={total.get()} />
      <button key="add" x={36} y={176} width={268} height={62} text="Add" onClick="add" />
      <button key="reset" x={320} y={176} width={124} height={62} text="Reset" onClick="reset" />
      <label key="state" x={36} y={282} width={266} height={34} text={enabled.get() ? "Counting" : "Paused"} />
      <switch key="enabled" x={356} y={272} width={88} height={44} checked={enabled.get()} onChange="toggle" />
      <label key="amount" x={36} y={354} width={300} height={32} text={`Step  ${step.get()}`} />
      <slider key="step" x={48} y={408} width={384} height={16} value={step.get()} onChange="step" />
    </view>,
    (action, value) => {
      if (action === "add" && enabled.get()) count.set(count.get() + step.get());
      else if (action === "reset") count.set(0);
      else if (action === "toggle") enabled.set(value === 1);
      else if (action === "step") step.set(value);
      print(`${action}: ${total.get()}`);
    },
    async () => { await sleep(16); return true; },
  );
}
