import { signal, computed, runPage } from "@embedts/sdk/view";
import { sleep } from "@embedts/sdk/system";

// Exercise compiler-selected updates without manual dirty flags.
export async function main(): Promise<void> {
  const pitch = signal(0);
  const speed = signal(640);
  const altitude = signal(148);
  const horizon = computed(() => 86 + 2 * pitch.get());
  const knots = computed(() => Math.floor(speed.get() / 10));
  const status = computed(() => speed.get() < 600 || altitude.get() < 120 ? "WARN" : "STAB");
  let tick = 0;
  await runPage(
    () => <view>
      <label key="mode" x={90} y={0} width={60} height={28} text={status.get()} />
      <label key="speed" x={0} y={96} width={42} height={24} text={`${knots.get()}`} />
      <label key="altitude" x={198} y={96} width={42} height={24} text={`${altitude.get()}`} />
      <canvas key="attitude" x={42} y={28} width={156} height={172} clear="#146cc4">
        <rect x={0} y={horizon.get()} width={156} height={172 - horizon.get()} fill="#854c1e" />
        <rect x={0} y={horizon.get()} width={156} height={2} fill="#f4f8ff" />
      </canvas>
    </view>,
    (action) => {},
    async () => {
      await sleep(50);
      tick++;
      if (tick === 1) pitch.set(4);
      if (tick === 2) speed.set(645); // Same formatted speed.
      if (tick === 3) speed.set(645); // Same input.
      if (tick === 4) speed.set(580);
      if (tick === 5) altitude.set(110);
      if (tick === 6) {
        speed.set(660);
        pitch.set(-3);
      }
      if (tick === 7) altitude.set(158);
      if (tick === 8) {
        speed.set(570);
        speed.set(660); // Reverted within one wake.
      }
      return tick < 9;
    },
  );
}
