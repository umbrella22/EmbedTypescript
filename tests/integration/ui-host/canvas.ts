import { cell, contains, tapped, meter, waveform } from "@embedts/sdk/canvas";
import { open, rgb } from "@embedts/sdk/display";
import { readTouch } from "@embedts/sdk/device";

export async function main(): Promise<number> {
  const r = cell({x: 0, y: 10, width: 101, height: 21}, 2, 1, 1, 2);
  if (!contains(r, 51, 10) || contains(r, 101, 11) || contains(r, 52, 31)) throw new Error("boundary");
  const input = await readTouch(513);
  if (tapped(r, input, input.releases)) throw new Error("repeated release");
  const s = open();
  try {
    s.begin();
    meter(s, r, 1.5, rgb(0), rgb(0x55ffaa));
    waveform(s, r, [-12, 0, 12], -1, 1, rgb(0xffffff));
    await s.present();
    return r.width;
  } finally {
    s.close();
  }
}
