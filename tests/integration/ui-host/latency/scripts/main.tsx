import { print, sleep } from "@embedts/sdk/system";
import { runPage, signal } from "@embedts/sdk/view";

// The centre pixel toggles only on a completed click. The independent
// animation deliberately invalidates a large area but never this pixel.
export async function main(): Promise<void> {
  const animate = true;
  const position = signal(0);
  const bit = signal(0);
  let ticks = 0;
  let clicks = 0;
  await runPage(
    () => <view onMount="start" onUnmount="stop">
      <canvas key="load" x={16} y={16} width={448} height={190} clear="#123447">
        <rect x={position.get()} y={36} width={36} height={120} fill="#52c1be" />
      </canvas>
      <canvas key="marker" x={208} y={208} width={64} height={64} clear="#000">
        <rect x={0} y={0} width={bit.get() * 64} height={64} fill="#fff" />
      </canvas>
      <button key="toggle" x={132} y={296} width={216} height={82} text="Toggle" onClick="tap" />
    </view>,
    action => {
      if (action === "tap") {
        clicks++;
        bit.set(1 - bit.get());
      }
      print(`probe ${action} clicks=${clicks} bit=${bit.get()}`);
    },
    async () => {
      await sleep(16);
      ticks++;
      if (animate) position.set(ticks % 400);
      return ticks < 540;
    },
  );
}
