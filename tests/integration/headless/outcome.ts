import { read } from "@fixture/meter/io";
import { serviceResult as attempt } from "@embedts/sdk/native";
import { print } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  let calls = 0;
  function channel(reject: boolean): string {
    calls++;
    if (reject) throw new Error("bad argument");
    return "A";
  }
  try {
    await attempt(read(channel(true), 2));
    print("unexpected request");
  } catch (e) {
    if (e instanceof Error) print(e.message);
  }
  const result = await attempt(read(channel(false), 2));
  const error = result.error;
  if (error !== undefined) {
    print(`${calls} ${result.ok} ${error.operation} ${error.kind} ${error.code ?? 0} ${error.message !== ""}`);
  } else {
    print(`${calls} ${result.ok} ${result.value?.value ?? 0} ${result.value?.label ?? "?"}`);
  }
}
