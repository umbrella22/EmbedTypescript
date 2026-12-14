import { readMotion, readTouch, supports, tone, buttonPressed, readBattery, getStringArg, getRgbArg } from "@embedts/sdk/device";
import { numberArray, u32 } from "@embedts/sdk/numeric";
import { print } from "@embedts/sdk/system";
import { nested, readOr as count } from "./recovery";

export async function main(): Promise<number> {
  const touch = await readTouch(513);
  const m = await readMotion(65537);
  if (touch.startX !== -20 || !touch.pressed || !m.gyroValid || !m.fresh || m.accelValid || !m.magValid) throw new Error("bad input");
  if (m.gy !== -40 || m.mz !== 3.25 || m.dropped !== 4 || m.pending !== 7 || m.sampleMs !== 4294967295) throw new Error("bad payload");
  const values = numberArray(u32(2));
  if (values.length !== 0) throw new Error("reserved elements must be invisible");
  for (const v of [m.mx, m.gy, m.heapBytes, m.peakBytes, m.endY]) values.push(v);
  print(JSON.stringify(values));
  if (await supports("future", 1)) throw new Error("unknown service advertised");
  if (!(await tone(440, 30))) throw new Error("tone");
  if (await buttonPressed(0)) throw new Error("button");
  const snapshot = await readBattery();
  if (!snapshot.valid || snapshot.milliamps !== -25 || snapshot.charging) throw new Error("battery");
  const label = await getStringArg("title\"\\\n团子");
  const color = await getRgbArg("color", 255);
  print(`${label} ${color} ${snapshot.percent}`);
  const a = await count("ok", 99);
  const b = await count("bad", 10);
  const c = await count("empty", 20);
  const d = await count("absent", 30);
  try {
    return a + b + c + d + nested(true) + nested(false);
  } catch {
    return -1;
  }
}
