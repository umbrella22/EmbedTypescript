import { print } from "@embedts/sdk/system";

export function main(): void {
  let sum = 0;
  for (let i = 0; i < 100; ++i) {
    if (i % 7 === 3) continue;
    const x = Math.floor(i * 120 / 100);
    sum += x;
  }
  print(`${sum}`);

  const samples = [31, 32, 33, 34];
  for (let j = -6; j <= 6; j += 3) {
    const index = (j + 6) / 3;
    const maybe = samples[index] ?? -1;
    try {
      print(`${Math.floor(j / 4)} ${j % 3 === 0} ${maybe} ${samples[index]!}`);
    } catch (e) {
      print(`${maybe} ${String(e)}`);
    }
  }

  let nested = 0;
  for (let i = 4; i >= 0; i -= 2) {
    try {
      if (i === 2) continue;
      for (let i = 2; i > 0; --i) {
        if (i === 1) break;
        nested += i;
      }
      nested += i;
    } finally {
      nested++;
    }
  }
  print(`${nested}`);

  // Negative zero must survive multiplication, signed remainder and division.
  for (let k = -2; k <= 0; k++) {
    print(`${1 / (k * 0)} ${1 / (k % 2)} ${k / 3} ${k * 2000000000}`);
  }

  // The last increment may cross a signed boundary without wrapping.
  for (let i = -0; i < 1; i++) print(`${1 / i}`);
  for (let i = 2147483647; i <= 2147483647; i++) print(`${i + 1}`);
  for (let i = 2147483645; i <= 2147483647; i++) print(`${i} ${i + 3}`);
  for (let i = -2147483646; i >= -2147483648; i -= 2) {
    if (i === -2147483646) continue;
    print(`${i} ${i - 3}`);
  }
  // The next value fits in i32 but already falls outside the loop bounds.
  for (let i = 2147483645; i <= 2147483646; i += 2) print(`${i}`);
  for (let i = -2147483646; i >= -2147483647; i -= 2) print(`${i}`);
  // A closure modifying the counter must keep the ordinary Number path.
  for (let i = 0; i < 5; i++) {
    function advance(): void { i++; }
    advance();
    print(`${i}`);
  }
  for (let i = 0; i < 3; i++) {
    const read = samples[i + 1]!;
    samples[i + 1] = read + 1;
    print(`${samples[i + 1]!}`);
  }
}
