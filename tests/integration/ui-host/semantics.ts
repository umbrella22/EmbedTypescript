// This exact entry runs in Node and is lowered by the S31 compiler in build.rs.
import { print } from "@embedts/sdk/system";

function numbers(values: number[]): string {
  let text = "";
  for (const value of values) text = text + "," + value;
  return text;
}

function rebindings(): void {
  let s = "a";
  print(s + (s = "b"));
  let values = [1, 2];
  const copy = values.map(x => {
    values = [5];
    return x;
  });
  print(`map ${numbers(copy)} ${numbers(values)}`);
  const original = values;
  values.push((values = [9]).length);
  print(`push ${numbers(original)} ${numbers(values)}`);
  values = [1, 2];
  let total = 0;
  for (const x of values) {
    total += x;
    values = [3];
  }
  print(`loop ${total} ${numbers(values)}`);
}

interface Size { width: number }
function width(r: Size): number { return r.width; }
function records(): void {
  let calls = 0;
  function wide() {
    calls++;
    return { width: 20, height: 30 };
  }
  function narrow(): Size { return wide(); }
  const r = wide();
  let assigned: Size = r;
  assigned = wide();
  const height = (assigned = wide()).height;
  const get: () => Size = () => r;
  print(`assignment ${height} ${width(get())}`);
  const nested = { size: r, name: "box" };
  function read(box: { size: Size; name: string }): string {
    return box.name + box.size.width;
  }
  print(`records ${width(r)} ${width(wide())} ${narrow().width} ${assigned.width} ${read(nested)} ${calls}`);
  const items: Size[] = [r];
  items.push(wide());
  print(`fields ${numbers(items.map(width))} ${numbers([r].map(width))}`);
  const made: Size[] = Array.from({ length: 2 }, (_, i) => r);
  const mapped: Size[] = [1, 2].map(wide);
  const projected: Size[] = [1, 2].map(x => ({ width: x, height: calls++ }));
  const lists: number[][] = [1, 2].map(() => []);
  print(`created ${numbers(made.map(width))} ${numbers(mapped.map(width))} ${lists.length}`);
  print(`projection ${numbers(projected.map(width))} ${calls}`);
  const empty: number[] = [];
  const untyped = [];
  const inferred = [];
  inferred.push(7);
  print(`inferred ${numbers(inferred)} ${[].length} ${new Set<string>([]).has("x")}`);
  const groups: { lists: string[][] } = { lists: [[]] };
  print(`empty ${empty.length} ${(untyped).length} ${groups.lists.length} ${numbers([])}`);
}

function callbacks(): void {
  function add(value: number, index: number): number { return value + index; }
  const values = [0, 1, 2];
  print(`named ${numbers(values.map(add))}`);
  print(`inline ${numbers(values.map((value, index) => value - index))}`);
  const key = (x: number): string => x === 0 ? "" : "key";
  print(`find ${values.findIndex(x => x)} ${values.findIndex(key)} ${values.findIndex((x, i) => i - x)}`);
  print(`find void ${values.findIndex(() => {})}`);
  const sorted = [2, 1];
  let appended = false;
  sorted.sort((x, y) => {
    if (!appended) {
      sorted.push(42);
      appended = true;
    }
    return x - y;
  });
  print(`sort ${appended} ${numbers(sorted)}`);
}

export function main(): void {
  rebindings();
  records();
  callbacks();
  for (const length of [2.5, -1, NaN, -Infinity, 0, 3]) {
    const items = Array.from({ length }, (_, i) => i);
    print(`from ${items.length} ${numbers(items)}`);
  }
  let order = 0;
  print(JSON.stringify({ z: order++, a: [order++, { q: true, b: null, t: "中\n\"\\" }] }));
  print(JSON.stringify([1e20, 1e21, 1e-6, 1e-7, 1000000000000000.25, -0, 0 / 0, Infinity, -Infinity]));
}
