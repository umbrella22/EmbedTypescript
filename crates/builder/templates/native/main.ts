import { sample, note } from "@example/room/sensor";
import { print } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  const value = await sample();
  if (!value.valid) throw new Error("invalid sample");
  const warm = value.celsius >= 25;
  await note(warm);
  print(warm ? "warm" : "cool");
}
