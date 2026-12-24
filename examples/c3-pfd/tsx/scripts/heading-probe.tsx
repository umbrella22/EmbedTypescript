import { signal, computed, runPage } from "@embedts/sdk/view";
import { sleep } from "@embedts/sdk/system";

// Separate wakes for pitch, heading, unchanged values and both together.
export async function main(): Promise<void> {
  const pitch = signal(0);
  const heading = signal(274);
  const caption = computed(() => `HDG ${heading.get()}°`);
  const horizon = computed(() => 86 + 2 * pitch.get());
  let tick = 0;
  await runPage(
    () => <view>
      <label key="heading" x={75} y={0} width={90} height={28} text={caption.get()} />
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
      if (tick === 2) heading.set(275);
      if (tick === 3) heading.set(275);
      if (tick === 4) {
        heading.set(276);
        pitch.set(-3);
      }
      return tick < 5;
    },
  );
}
