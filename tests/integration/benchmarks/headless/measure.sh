#!/usr/bin/env bash
# Usage: measure.sh <compiler> <sdk> <new output directory> [rv32]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
rv="$here/../../static/rv32"
out=$3
target=$(rustc --print host-tuple)
if [[ ${4:-} == rv32 ]]; then target=riscv32imac-unknown-none-elf; fi
mkdir "$out"
"$1" build "$here/../../headless/telemetry.ts" --sdk "$2" --mode static \
  --emit staticlib --target "$target" --locked --offline --out "$out/app"
if [[ $target == riscv32imac-unknown-none-elf ]]; then
  pre=${RISCV_PREFIX:-riscv64-unknown-elf-}
  "${pre}gcc" -std=c11 -Wall -Wextra -Werror -Os -march=rv32imac_zicsr -mabi=ilp32 \
    -ffreestanding -nostdlib -nostartfiles -fno-builtin -mno-relax -msmall-data-limit=0 \
    -I"$out/app" -I"$rv" "$rv/start.S" "$here/telemetry.c" "$out/app/libembedts_app.a" \
    -Wl,--gc-sections,--no-relax -T "$rv/ram.ld" -o "$out/measure.elf"
  "${pre}size" "$out/measure.elf"
  "${pre}nm" "$out/measure.elf" > "$out/symbols.txt"
  if grep -Ei 'lvgl|[[:space:]]lv_|framebuffer' "$out/symbols.txt"; then exit 1; fi
  spike --isa=rv32imac_zicntr -m1 "$out/measure.elf"
else
  "${CC:-cc}" -std=c11 -Wall -Wextra -Werror -O2 -I"$out/app" "$here/telemetry.c" \
    "$out/app/libembedts_app.a" -lm -o "$out/measure"
  "$out/measure"
fi
