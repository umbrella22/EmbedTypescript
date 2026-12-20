import { print, sleep } from "@embedts/sdk/system";

async function probe(fail: boolean): Promise<number> {
  try {
    if (fail) throw new Error("lost");
    return 7;
  } catch (err) {
    print(String(err));
    return 8;
  } finally {
    await sleep(5);
    print("cleanup");
    if (fail) throw new Error("override");
  }
}

export async function main(): Promise<void> {
  const result = await probe(false);
  print(`ok ${result}`);
  try {
    await probe(true);
  } catch (err) {
    if (err instanceof Error) print(err.message);
  }
}
