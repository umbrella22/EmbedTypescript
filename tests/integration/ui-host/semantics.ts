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

function patterns(): void {
  let log = "";
  function record(n: number): number { log += n; return n; }
  function defaults(a = record(3), b = a * 2, ...more: number[]): number {
    let sum = a + b;
    for (let value of more) { value++; sum += value; }
    return sum;
  }
  const option = (s = "fallback", flag = true): string => flag ? s : "no";
  print(`defaults ${defaults()} ${defaults(0, undefined)} ${defaults(undefined, record(2), 5, 6)} ${log}`);
  print(`falsy ${option()} / ${option("")} / ${option("", false)}`);
  const [a, , b = record(6)] = [record(4), record(5), undefined];
  print(`slots ${a} ${b} ${log}`);
  const words = ["a"];
  let { a: first, a: second, nested: { items } } = { a: "abc", nested: { items: words } };
  first += "!";
  items[0] = second;
  print(`pattern ${first} ${words[0]!}`);
}

function control(): void {
  let order = "";
  function probe(i: number): number { order += i; return i; }
  let i = 0;
  for (i = 0; i < 4; ++i) {
    switch (probe(i)) {
      case probe(0): order += "z"; continue;
      default: order += "d";
      case probe(1): order += "b"; break;
      case probe(3): {
        const v = i + 1;
        switch (v) { case 4: order += "x"; break; }
        break;
      }
    }
    order += ".";
  }
  for (; i < 6;) i++;
  for (let j = 0;;j++) { if (j === 2) break; i++; }
  for (;;) { if (i > 8) break; i++; }
  for (;i < 11;i++) continue;
  for (let n = 0; n < 2;) n++;
  for (;;i++) { if (i === 12) break; }
  for (let n = 0;;) { if (n++ > 0) break; }
  print(`loop ${order} ${i}`);
}

function indexes(): void {
  let xs = [1, 2, 3];
  const alias = xs;
  let i = 0;
  const p = xs[i++]!++;
  const q = ++xs[i++]!;
  const r = xs[i++]! += (xs = [5])[0]!;
  xs[0]! *= 4;
  xs[0]! /= 2;
  xs[0]! %= 6;
  print(`indexes ${p} ${q} ${r} ${i} ${numbers(alias)} ${numbers(xs)}`);
  const wide = {width: 7, height: 9};
  const sizes: Size[] = [{width: 0}];
  const h = (sizes[0] = wide).height;
  let chosen = [10];
  const original = chosen;
  chosen[(chosen = [42]).length - 1] = 20;
  const matrix = [[0]];
  matrix[0]![0] = (xs[0] = 9);
  print(`alias ${sizes[0]!.width} ${h} ${original[0]!} ${chosen[0]!} ${matrix[0]![0]!}`);
}

interface Reading { volts?: number; label?: string; nested?: { valid?: boolean } }

function optional(): void {
  let count = 0;
  function fallback(): number { count++; return 50; }
  function volts(sample?: Reading): number { return sample?.volts ?? fallback(); }
  function first(xs: number[]): number | undefined { return xs[0]; }
  function choose(value?: number): number {
    if (value === undefined) return -1;
    return value + 1;
  }
  const known: Reading = {volts: 0, label: "", nested: {valid: false}};
  const missing: Reading = {};
  print(`optional ${volts()} ${volts(known)} ${volts(missing)} ${count}`);
  print(`fields ${known.label ?? "bad"}/${known.nested?.valid ?? true}/${missing.nested?.valid ?? true}`);
  const values = [0];
  const absent = values[3];
  function lookup(xs?: number[]): number { return xs?.[count++] ?? 77; }
  const [head, , last = fallback()] = values;
  const { volts: backup = fallback() } = missing;
  const { volts: measured = fallback() } = known;
  print(`pattern ${head ?? -1} ${last} ${backup} ${measured} ${lookup()} ${count} ${lookup([0])} ${count}`);
  print(`array ${values[0] ?? fallback()} ${absent ?? fallback()} ${count} ${first([]) ?? 8}`);
  print(`guard ${choose()} ${choose(0)} ${choose(first([]))} ${choose(first([2]))}`);
}

function narrowed(): void {
  function maybe(value?: number): number | undefined {
    if (value === undefined) return;
    return value > 0 ? value : undefined;
  }
  let current: number | undefined = undefined;
  print(`empty ${current === undefined} ${current ?? 12} ${maybe(current) ?? 5}`);
  const next = (current = 3) + 2;
  current++;
  current *= 2;
  print(`present ${next} ${current} ${current !== undefined}`);
  current = maybe(0);
  print(`cleared ${current === undefined} ${current ?? 5}`);
  current = undefined;
  const reset = current ?? 6;
  print(`reset ${reset} ${(reset > 0 ? maybe(9) : undefined) ?? 11}`);
  const inferred = (a?: number) => a ?? 0;
  function change(n?: number): void { current = n; }
  change(42);
  print(`changed ${current ?? 5} ${current === undefined} ${inferred(current)} ${current ? 1 : 0}`);
  current = 6;
  change();
  print(`cleared again ${current ?? 5} ${current !== undefined} ${inferred(current)}`);
  print(`inferred ${inferred(1)} ${inferred()}`);
  function label(data?: Reading): string {
    if (data?.label !== undefined) return data?.label;
    return "missing";
  }
  print(`narrowed ${label({label: "ok"})} ${label()}`);
}

function errors(): void {
  let log = "";
  function run(n: number): number {
    try {
      if (n > 0) throw new Error("sensor");
      return 1;
    } catch (error) {
      if (error instanceof Error) log += error.message;
      if (n > 1) throw error;
      return 2;
    } finally {
      log += "!";
      if (n === 3) return 3;
      if (n === 4) throw new Error("cleanup");
    }
  }
  for (const n of [0, 1, 2, 3, 4]) {
    try {
      const result = run(n);
      print(`ok ${result} ${log}`);
    } catch (e) {
      print(`error ${String(e)} ${log}`);
    }
  }
}

function jumps(): void {
  let log = "";
  for (let i = 0; i < 6; i++) {
    try {
      switch (i) {
        case 0:
        case 1:
          try {
            if (i === 0) break; // switch, not the loop
            continue;
          } finally { log += "s"; }
      }
      if (i === 2) throw new Error("skip");
      if (i >= 3) break;
      log += "ok";
    } catch (e) {
      log += String(e);
      continue;
    } finally {
      log += i;
      if (i === 3) continue; // override a pending break
    }
    log += ".";
  }
  print(`jumps ${log}`);
}

function visits(): void {
  const xs = [1, 2, 3];
  const kept = xs.filter((n, i) => {
    if (i === 0) {
      xs.push(4);
      xs[1] = 7;
    }
    return n > 1;
  });
  let calls = 0;
  const found = xs.find((n, i) => {
    if (n !== 7) return false;
    xs[i] = 8;
    return true;
  });
  const some = xs.some(n => { calls++; return n === 8; });
  const all = xs.every(n => { calls++; return n < 4; });
  const out: number[] = [];
  kept.forEach((n, i) => out.push(n + i));
  const empty: number[] = [];
  print(`visits ${numbers(out)} ${found ?? 0} ${some} ${all} ${calls} ${empty.every(n => false)} ${empty.some(n => true)}`);
  const readings = [{ volts: 0 }, { volts: 4 }];
  print(`found ${readings.find(({volts}) => volts > 2)?.volts ?? 9} ${empty.find(n => true) ?? 5}`);
  try {
    xs.forEach(n => { if (n === 8) throw new Error("interrupted"); calls++; });
  } catch (e) { print(`stopped ${String(e)} ${calls}`); }
}

function spreads(): void {
  let calls = "";
  const items = [0];
  function sample(x: number) { calls += x; return { x, items }; }
  const copy = { ...sample(1), ...sample(2), x: sample(3).x };
  copy.items[0] = 9;
  const base: Reading = { volts: 3 };
  const wide = { ...base, label: "mV" };
  print(`spread ${calls} ${copy.x} ${items[0]!} ${wide.volts ?? 0} ${wide.label} ${wide.nested?.valid ?? true}`);
}

function sets(): void {
  const values = new Set<number>([NaN, -0, +0, 3, Infinity, -Infinity]);
  const holder = { values };
  const alias = holder.values;
  alias.add(NaN).add(0).add(3);
  print(`keys ${values.size} ${values.has(-0)} ${values.delete(NaN)} ${values.has(NaN)}`);
  const flags = new Set<boolean>();
  flags.add(false).add(true);
  alias.clear();
  const words = new Set(["a", "a", "b"]);
  print(`sets ${values.size} ${flags.size} ${flags.delete(false)} ${words.delete("c")} ${words.size}`);
}

interface Packet { value?: number | null; label: string | null }

function nullish(): void {
  let probes = 0;
  function missing(): number { probes++; return 5; }
  function inspect(input?: number | null): string {
    if (input === null) return "null";
    if (input === undefined) return "undefined";
    return `value:${input}`;
  }
  function pick(p: Packet | null): number | null | undefined { return p?.value; }
  function reading(p: Packet | null): string {
    const label = p?.label;
    return label === undefined ? "-" : label === null ? "null" : label;
  }
  function unpack({value = missing()}: Packet): string { return inspect(value); }
  const packets: Packet[] = [
    {label: null}, {label: "", value: null}, {label: "ok", value: 0}
  ];
  for (const p of packets) {
    print(`tags ${inspect(pick(p))} ${reading(p)} ${unpack(p)} ${p.value ?? missing()} ${probes}`);
  }
  print(`empty packet ${inspect(pick(null))} ${reading(null)}`);
  let n: number | null | undefined = null;
  print(`null ${n === null} ${n === undefined} ${n ?? 4}`);
  n = 1;
  n++;
  print(`increment ${n} ${n === null} ${n !== undefined}`);
  n = undefined;
  print(`absent ${n === null} ${n === undefined} ${n ?? 6}`);
}

interface Patch { value?: number | undefined }
function presence(): void {
  const patches: Patch[] = [{}, {value: undefined}, {value: 0}];
  for (const patch of patches) {
    const next = {value: 7, ...patch};
    const copy = { ...patch };
    print(`present ${"value" in patch} ${"value" in copy} ${next.value ?? 9}`);
  }
  const empty: { volts?: number } = {};
  const old = { volts: 1, ...empty };
  print(`keep ${old.volts} ${"volts" in empty}`);
}

function maps(): void {
  const levels = new Map<number, string>();
  const alias = levels.set(-0, "zero").set(NaN, "nan");
  alias.set(0, "new");
  print(`map ${levels.size} ${levels.get(-0)!} ${alias.get(0 / 0) ?? "?"} ${levels.has(1)}`);
  const counts = new Map<string, number>();
  counts.set("a", (counts.get("a") ?? 0) + 1);
  counts.set("a", (counts.get("a") ?? 0) + 1);
  const flags = new Map<boolean, boolean>();
  flags.set(false, false);
  print(`lookup ${counts.get("a")!} ${flags.get(false) ?? true} ${alias.delete(NaN)} ${levels.delete(NaN)}`);
  levels.clear();
  print(`reset ${alias.size}`);
}

function defaults(): void {
  function tagged(n: number | null = 8): number { return n ?? -1; }
  function unpack({x = 3}: {x?: number} = {}): number { return x; }
  function fresh(items: number[] = []): number { return items.push(2); }
  function narrowed(n: number | null | undefined): void {
    function a(x: number | null) { return x ?? -2; }
    function b(x: number | undefined) { return x ?? -3; }
    if (n !== undefined) print(`a ${a(n)}`);
    if (n !== null) print(`b ${b(n)}`);
    print(`tagged ${tagged(n)}`);
  }
  narrowed(null); narrowed(undefined); narrowed(0);
  print(`defaults ${tagged()} ${unpack()} ${unpack({x:0})} ${fresh()} ${fresh([2])} ${fresh()}`);
}

function json_tags(): void {
  const b = JSON.parse('{"x":false}') as {x?: boolean};
  print(`boolean ${b.x ?? true}`);
  let previous: number | null | undefined;
  const mode = "idle";
  print(JSON.stringify({mode, previous}));
  previous = null;
  print(JSON.stringify({previous, mode}));
  previous = 0;
  print(JSON.stringify({previous, mode}));
  const n: number | null = null;
  print(JSON.stringify({n: n, empty: undefined, next: 0}));
  for (const raw of ['{"label":null}', '{"label":"x","value":null}', '{"label":"y","value":0}']) {
    const p = JSON.parse(raw) as Packet;
    const message = JSON.stringify({sample: p.value, label: p.label, list: [p.value, null]});
    print(`json ${"value" in p} ${message}`);
  }
}

export function main(): void {
  maps();
  defaults();
  json_tags();
  presence();
  nullish();
  jumps();
  visits();
  spreads();
  sets();
  errors();
  optional();
  narrowed();
  patterns();
  control();
  indexes();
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
