import { sleep } from "@embedts/sdk/system";
import { runPage, signal } from "@embedts/sdk/view";

export async function main(): Promise<void> {
  const step = signal(0);
  await runPage(
    () => <view>
      <label key="step" x={120} y={140} width={240} height={48} text={`Step ${step.get()}`} />
      <progress key="level" x={120} y={220} width={240} height={32} value={step.get()} />
    </view>,
    action => {},
    async () => {
      await sleep(32);
      step.set(step.get() + 1);
      return step.get() < 64;
    },
  );
}
