import { open } from "@embedts/sdk/display";
import { signal, computed } from "@embedts/sdk/view";
import { nowMs, print } from "@embedts/sdk/system";
import { at, setAt } from "@embedts/sdk/game";

function percentile(hist: number[], n: number, p: number): number {
  let count = 0;
  for (let i = 0; i < hist.length; i++) {
    count += at(hist, i);
    if (count * 100 >= n * p) return i;
  }
  return hist.length;
}

export async function main(): Promise<void> {
  const screen = open();
  const tick = signal(0);
  const x = computed(() => 48 + (tick.get() % 96) * 4);
  const hist: number[] = Array.from({ length: 501 }, (_, i) => 0);
  try {
    const start = nowMs();
    let last = start, late = 0, worst = 0;
    // The first delta can be blocked by the initial full-screen upload.
    let firstGap = 0, restMax = 0;
    for (let i = 0; i < 192; i++) {
      tick.set(i);
      // Change just the redraw mode to "full" for the control run.
      const changed = await screen.present(
        <scene clear="#07121d" redraw="auto">
          <rect x={42} y={160} width={396} height={160} fill="#102635" />
          <rect x={42} y={239} width={396} height={2} fill="#386678" />
          <rect x={x.get()} y={212} width={12} height={56} fill="#58e1c1" />
          <rect x={x.get() + 12} y={231} width={6} height={18} fill="#e6fafa" />
          <rect x={232} y={184} width={16} height={112} fill="#ffaf67" />
        </scene>
      );
      if (!changed) throw new Error("moving frame not published");
      const done = nowMs();
      if (i > 0) {
        const dt = done - last;
        const bucket = Math.min(500, dt);
        setAt(hist, bucket, at(hist, bucket) + 1);
        if (dt > 40) late++;
        worst = Math.max(worst, dt);
        if (i === 1) firstGap = dt;
        else restMax = Math.max(restMax, dt);
      }
      last = done;
    }
    print(`pulse n=192 ms=${last - start} late40=${late} p95=${percentile(hist, 191, 95)} p99=${percentile(hist, 191, 99)} max=${worst} firstGap=${firstGap} restMax=${restMax}`);
  } finally { screen.close(); }
}
