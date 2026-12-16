import { at } from "@embedts/sdk/game";
import { readText, writeText } from "@embedts/sdk/storage";
import { print } from "@embedts/sdk/system";

// Fixed-width rows: host time ms, acceleration mg, gyro deg/s, magnetic field
// in tenths of µT and validity flags (1 accel, 2 gyro, 4 magnetic snapshot).
export const width = 11;
export const rows = 100;

export async function save(data: number[]): Promise<boolean> {
  try {
    const encoded = JSON.stringify(data);
    await writeText("motion-v1.json", encoded);
    const check = await readText("motion-v1.json");
    return encoded === check;
  } catch {
    print("motion.save failed");
  }
  return false;
}

export async function load(): Promise<number[]> {
  try {
    const text = await readText("motion-v1.json");
    const data = JSON.parse(text) as number[];
    if (data.length === rows * width) return data;
  } catch {
    print("motion.load unavailable");
  }
  const empty: number[] = [];
  return empty;
}

// Emit at most five rows between input polls. The caller keeps an immutable
// snapshot, so replay and recording can continue while the USB stream drains.
export function exportChunk(data: number[], offset: number): number {
  if (offset === 0) print("motion.csv ms,ax,ay,az,gx,gy,gz,mx10,my10,mz10,valid");
  const end = Math.min(data.length, offset + 5 * width);
  for (let i = offset; i < end; i += width) {
    let line = `motion.csv ${at(data, i)}`;
    for (let j = 1; j < width; j++) line = `${line},${at(data, i + j)}`;
    print(line);
  }
  if (end < data.length) return end;
  print("motion.csv end");
  return -1;
}
