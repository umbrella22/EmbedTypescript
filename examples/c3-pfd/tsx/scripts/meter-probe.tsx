import { signal, computed, runPage } from "@embedts/sdk/view";
import { sleep } from "@embedts/sdk/system";

// Integer tenths. Negative readings model cooling and reverse power.
export async function main(): Promise<void> {
  const raw = signal(-231);
  const power = signal(-49);
  const limit = signal(5);
  const temperature = computed(() => Math.floor(raw.get() / 10));
  const watts = computed(() => Math.min(limit.get(), Math.max(0, Math.floor(Math.abs(power.get()) / 10))));
  const alarm = computed(() => temperature.get() < -24 || watts.get() >= 5 ? "WARN" : "OK");
  let tick = 0;
  await runPage(
    () => <view>
      <label key="temperature" x={0} y={0} width={80} height={28} text={`${temperature.get()} C`} />
      <label key="power" x={80} y={0} width={80} height={28} text={`${watts.get()} W`} />
      <label key="alarm" x={160} y={0} width={80} height={28} text={alarm.get()} />
    </view>,
    (action) => {},
    async () => {
      await sleep(50);
      tick++;
      if (tick === 1) raw.set(-239);
      if (tick === 2) power.set(49);
      if (tick === 3) power.set(67);
      if (tick === 4) raw.set(-241);
      if (tick === 5) limit.set(3);
      if (tick === 6) raw.set(-230);
      if (tick === 7) {
        power.set(0);
        power.set(67);
      }
      if (tick === 8) {
        limit.set(8);
        raw.set(248);
      }
      return tick < 9;
    },
  );
}
