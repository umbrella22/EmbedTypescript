import { open, rgb } from "@embedts/sdk/display";
import { nowMs, print, sleep } from "@embedts/sdk/system";
import { at, boolArg, numberArg, Random } from "@embedts/sdk/game";

interface Particle {
  offset: number;
  speed: number;
  radius: number;
  color: number;
}

export async function main(): Promise<void> {
  const duration = Math.floor(numberArg("phase_ms", 8000, 1000, 30000));
  const cooperative = boolArg("cooperative", true);
  const random = new Random(241);
  const panel = rgb(0x071018);
  const viewport = rgb(0x0b1c27);
  const grid = rgb(0x174054);
  const border = rgb(0x31859a);
  const palettes = [rgb(0x29b2d4), rgb(0x47e4bb), rgb(0xffc16e), rgb(0xdf6489)];
  const particles: Particle[] = [];
  for (let i = 0; i < 144; i++) {
    particles.push({
      offset: random.int(0, 15),
      speed: random.int(1, 4),
      radius: random.int(1, 3),
      color: at(palettes, random.int(0, 3)),
    });
  }

  const screen = open();
  try {
    const info = screen.info();
    if (info.width !== 480 || info.height !== 480)
      throw new Error("particle benchmark requires a 480 × 480 panel");

    for (const full of [true, false]) {
      for (const fps of [15, 20, 30, 0]) {
        const period = fps > 0 ? 1000 / fps : 0;
        const mode = full ? "full" : "local";
        const start = nowMs();
        let deadline = start;
        let frames = 0;
        let missed = 0;
        let late = 0;
        let work = 0;
        let present = 0;

        print(`radar.begin mode=${mode} fps=${fps} t=${start} dur=${duration} yield=${cooperative}`);
        while (nowMs() < start + duration) {
          const frameStart = nowMs();
          screen.begin();
          if (full || frames === 0) {
            screen.fillRect(0, 0, 480, 480, panel);
            if (cooperative) await sleep(0);
            screen.text(128, 89, "PARTICLE RADAR", { fontSize: 18, color: border });
            screen.text(128, 372, "TRACKING 144 TARGETS", { fontSize: 12, color: border });
            if (cooperative) await sleep(0);
          }
          screen.fillRect(128, 128, 224, 224, viewport);
          screen.roundRect(128, 128, 224, 224, 8, border);
          if (cooperative) await sleep(0);
          for (let n = 0; n < 12; n++) {
            const axis = 144 + n * 16;
            screen.line(axis, 144, axis, 335, grid);
            screen.line(144, axis, 335, axis, grid);
            if (cooperative && (n + 1) % 4 === 0) await sleep(0);
          }

          const sweep = 136 + (frames * 3) % 208;
          screen.fillTriangle(sweep - 4, 136, sweep + 4, 136, sweep, 344, 0x8845dbb6);
          screen.line(sweep, 136, sweep, 344, border);
          screen.circle(240, 240, 24 + (frames * 2) % 70, border);
          screen.circle(240, 240, 24 + (frames * 2 + 35) % 70, grid);
          if (cooperative) await sleep(0);

          for (let i = 0; i < particles.length; i++) {
            const p = at(particles, i);
            const x = 148 + (i % 12) * 16 + (frames * p.speed + p.offset) % 9;
            const y = 148 + Math.floor(i / 12) * 16 + (frames + i + p.offset) % 9;
            screen.fillCircle(x, y, p.radius, p.color);
            if (cooperative && (i + 1) % 12 === 0) await sleep(0);
          }

          const submit = nowMs();
          if (!(await screen.present())) throw new Error("missing particle frame");
          const finished = nowMs();
          work += submit - frameStart;
          present += finished - submit;
          frames++;

          if (period > 0) {
            deadline += period;
            if (finished > deadline) {
              late++;
              const skipped = Math.floor((finished - deadline) / period);
              missed += skipped;
              deadline += skipped * period;
            }
            const delay = Math.floor(deadline - nowMs());
            if (delay > 0) await sleep(delay);
          }
        }
        const end = nowMs();
        print(`radar.end mode=${mode} fps=${fps} t=${end} n=${frames} late=${late} miss=${missed} draw=${work} wait=${present}`);
      }
    }
    print("radar.done");
  } finally {
    screen.close();
  }
}
