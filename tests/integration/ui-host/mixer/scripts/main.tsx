import { print, sleep } from "@embedts/sdk/system";
import { computed, runPage, signal } from "@embedts/sdk/view";

// One View lease. Adjust the gain or move the playhead by tapping Next.
export async function main(): Promise<void> {
  const beat = signal(0);
  const gain = signal(60);
  const head = computed(() => 15 + beat.get() * 32);
  const peak = computed(() => gain.get() + 40);
  await runPage(
    () => <view theme={{color: "#ebf6fa", accent: "#287cc9", radius: 12, font: "title"}}>
      <label key="title" x={32} y={32} width={276} height={44} text="Pulse mixer" />
      <label key="step" x={343} y={32} width={115} height={44} text={`${beat.get() + 1} / 12`} />
      <canvas key="track" x={32} y={98} width={416} height={224} clear="#182f40">
        <rect x={-8} y={60} width={440} height={1} fill="#26495a" />
        <rect x={-8} y={110} width={440} height={1} fill="#26495a" />
        <rect x={20} y={132} width={22} height={28} fill="#55d4ba" />
        <rect x={52} y={86} width={22} height={74} fill="#55d4ba" />
        <rect x={84} y={160 - peak.get()} width={22} height={peak.get()} fill="#55d4ba" />
        <rect x={116} y={116} width={22} height={44} fill="#55d4ba" />
        <rect x={148} y={96} width={22} height={64} fill="#55d4ba" />
        <rect x={180} y={39} width={22} height={121} fill="#55d4ba" />
        <rect x={212} y={160 - gain.get()} width={22} height={gain.get()} fill="#55d4ba" />
        <rect x={244} y={110} width={22} height={50} fill="#55d4ba" />
        <rect x={276} y={78} width={22} height={82} fill="#55d4ba" />
        <rect x={308} y={160 - peak.get()} width={22} height={peak.get()} fill="#55d4ba" />
        <rect x={340} y={82} width={22} height={78} fill="#55d4ba" />
        <rect x={372} y={122} width={22} height={38} fill="#55d4ba" />
        <rect x={head.get()} y={18} width={3} height={218} fill="#ffb854" />
        <rect x={head.get()} y={18} width={32} height={5} fill="#ffb854" />
        <rect x={0} y={160} width={416} height={2} fill="#82acb8" />
      </canvas>
      <button key="next" x={286} y={278} width={144} height={64} text="Next" onClick="next" />
      <label key="gain" x={32} y={358} width={300} height={38} text={`Gain  ${gain.get()}%`} />
      <slider key="level" x={48} y={423} width={384} height={14} value={gain.get()} onChange="gain" />
    </view>,
    (action, value) => {
      if (action === "next") beat.set((beat.get() + 1) % 12);
      if (action === "gain") gain.set(value);
      print(`${action}: step ${beat.get() + 1}, gain ${gain.get()}`);
    },
    async () => { await sleep(16); return true; },
  );
}
