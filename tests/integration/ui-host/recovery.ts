import { readText } from "@embedts/sdk/storage";

export async function readOr(path: string, fallback: number): Promise<number> {
  try {
    const text = await readText(path);
    const values = JSON.parse(text) as number[];
    if (values.length === 0) throw new Error("empty");
    return values.length;
  } catch {
    return fallback;
  }
}

export function nested(fail: boolean): number {
  try {
    try {
      if (fail) throw new Error("inner");
      return 1;
    } catch {
      throw new Error("outer");
    }
  } catch {
    return 2;
  }
}
