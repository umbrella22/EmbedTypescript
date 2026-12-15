import { print } from "@embedts/sdk/system";
import { readMotion, readBattery } from "@embedts/sdk/device";
import { runPage, signal } from "@embedts/sdk/view";

export async function main(): Promise<void> {
  const battery = await readBattery();
  const x = signal(0);
  let samples = 0, ticks = 0, dropped = 0;
  await runPage(
    () => <view>
      <label key="battery" x={80} y={80} width={320} height={48} text={`Battery ${battery.percent}%`} />
      <canvas key="motion" x={80} y={160} width={320} height={120} clear="#152635">
        <rect x={x.get()} y={12} width={8} height={96} fill="#57c5c5" />
      </canvas>
      <button key="reset" text="Reset" x={140} y={310} width={200} height={48} onClick="reset" />
    </view>,
    action => { if (action === "reset") x.set(0); },
    async () => {
      const m = await readMotion(60);
      ticks++;
      if (m.fresh) {
        samples++;
        dropped = m.dropped;
        x.set((m.sequence * 4) % 312);
      }
      return ticks < 128;
    },
  );
  print(`full fresh=${samples} dropped=${dropped}`);
}
