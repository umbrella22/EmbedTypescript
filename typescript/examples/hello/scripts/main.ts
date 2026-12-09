import { emit } from "@dango/sdk/native";

export function main(): number {
  emit(42);
  return 42;
}
