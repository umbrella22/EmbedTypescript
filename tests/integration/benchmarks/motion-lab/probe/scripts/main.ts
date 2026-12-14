import { open, rgb } from "@embedts/sdk/display";
import { cell, waveform, meter } from "@embedts/sdk/canvas";
import {
  readTouch, readMotion, supports, readBattery, buttonPressed,
  getStringArg, getRgbArg,
} from "@embedts/sdk/device";
import { readText } from "@embedts/sdk/storage";
import { print, sleep } from "@embedts/sdk/system";

async function recover(): Promise<number> {
  try {
    await readText("nonexistent.txt");
    return 0;
  } catch {
    return 1;
  }
}

export async function main(): Promise<void> {
  const h = await readBattery();
  const label = await getStringArg("label");
  const tint = await getRgbArg("tint", 2);
  const bad = await supports("photos.list", 1);
  const pin = await buttonPressed(0);
  const ok = await recover();
  print(`probe.snapshot battery=${h.percent} valid=${h.valid} label=${label} color=${tint} photo=${bad} button=${pin} caught=${ok}`);
  if (bad || label !== "sensor" || tint !== 1056832 || ok !== 1) throw new Error("typed sdk probe failed");
  const s = open();
  try {
    const area = { x: 104, y: 146, width: 272, height: 180 };
    const graph = cell(area, 1, 2, 0, 8);
    const bar = cell(area, 1, 2, 1, 8);
    s.begin(rgb(0x07121d));
    s.text(108, 92, "S31   /   INPUT CHECK", { fontSize: 18, color: rgb(0x7ce8c0) });
    waveform(s, graph, [-10, 0, 5, -2, 4, 0, 10], -5, 5, rgb(0x65d7fa));
    meter(s, bar, h.percent / 100, rgb(tint), rgb(0x7ce8c0));
    await s.present();
    const first = await readMotion(500);
    // Intentionally overflow, then check sequence accounting and clean restarts.
    await sleep(950);
    const m = await readMotion(0);
    print(`probe.queue first=${first.sequence} seq=${m.sequence} drop=${m.dropped} pending=${m.pending}`);
    if (first.sequence !== 1 || m.dropped < 1 || m.pending !== 31 || m.sequence !== m.dropped + 2) {
      throw new Error("FIFO state");
    }
    print("probe.wait 60000");
    while (true) { await readTouch(60000); }
  } finally {
    s.close();
  }
}
