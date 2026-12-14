import { at } from "@dango/sdk/game";
import { readText, writeText } from "@dango/sdk/storage";
import { print, sleep } from "@dango/sdk/system";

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

export async function exportCsv(data: number[]): Promise<void> {
  print("motion.csv ms,ax,ay,az,gx,gy,gz,mx10,my10,mz10,valid");
  for (let i = 0; i < data.length; i += width) {
    let line = `motion.csv ${at(data, i)}`;
    for (let j = 1; j < width; j++) line = `${line},${at(data, i + j)}`;
    print(line);
    if (i % (width * 5) === 0) await sleep(2);
  }
  print("motion.csv end");
}
