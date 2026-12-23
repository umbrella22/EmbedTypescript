import { print, sleep } from "@embedts/sdk/system";
import { computed, signal, runPage } from "@embedts/sdk/view";

function sample(value: number): number {
  print("sample");
  return value;
}

export async function main(): Promise<void> {
  const raw = signal(0);
  const limit = signal(3);
  const divisor = signal(1);
  const level = computed(() => Math.min(limit.get(), Math.max(0, Math.floor(Math.abs(raw.get()) / 10))));
  const zero = computed(() => Math.floor(0 / divisor.get()));
  // The second argument is effectful only on a cold branch.
  const probe = computed(() => Math.max(0, raw.get() < 0 ? sample(raw.get()) : 0));
  let tick = 0;
  await runPage(
    () => <view>
      <column x={0} y={0} width={240} height={240}>
        <label key="level" text={`${level.get()}`} />
        <label key="mixed" text={`${raw.get()}:${level.get()}`} />
        <label key="sign" text={`${1 / zero.get()}`} />
        <label key="probe" text={`${probe.get()}`} />
      </column>
    </view>,
    action => {},
    async () => {
      await sleep(10);
      tick++;
      if (tick === 1) raw.set(4);
      if (tick === 2) { raw.set(-12); divisor.set(-1); }
      if (tick === 3) { limit.set(0); divisor.set(0); }
      if (tick === 4) divisor.set(-0);
      if (tick === 5) { raw.set(12); limit.set(3); }
      if (tick === 6) raw.set(0);
      return tick <= 6;
    },
  );
}
