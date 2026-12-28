import { print } from "@embedts/sdk/system";

export function main(): void {
  let i = 0;
  print(`温度 ${++i}${++i}° ${true} ${false} ${-0}`);
  print(`${`片段 ${i}`}`);
  print(`${1e-7} / ${1e21} / ${Infinity} / ${NaN}`);
  const values = [2];
  try {
    print(`${++i} / ${values[4]!} / ${++i}`);
  } catch {
    print(`${i}`);
  }
  function classify(name: string, other: string, maybe?: string): void {
    print(`${name === "ready"} ${`off` !== (name)} ${name === other}`);
    if (maybe !== undefined && maybe === "ready") print(maybe);
    let mode = name;
    print(`${mode === (mode = "off")} ${mode}`);
  }
  classify("ready", "ready", "ready");
}
