import { emit } from "@embedts/sdk/native";

export function main(): number {
  emit(42);
  return 42;
}
