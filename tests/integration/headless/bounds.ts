// Intentional differences from JS: writes are dense, ! checks at runtime.
import { print } from "@embedts/sdk/system";

export function main(): void {
  invalid_json();
  const history = [4, 0];
  try {
    history[2] = 42;
    print("unexpected growth");
  } catch {
    print(`missing ${history[2] ?? -1} length ${history.length}`);
  }
  try {
    const invalid = history[9]!;
    print(`invalid ${invalid}`);
  } catch {
    print("index rejected");
  }
  print(`preserved ${history[0]!} ${history[1]!}`);
}

function invalid_json(): void {
  for (const raw of ["[]", "{}", '{"a":null}', '{"a":0,"b":null}']) {
    try {
      const sample = JSON.parse(raw) as { a: number; b?: number };
      print(`unexpected ${sample.a} ${sample.b ?? 0}`);
    } catch {
      print("invalid packet");
    }
  }
}
