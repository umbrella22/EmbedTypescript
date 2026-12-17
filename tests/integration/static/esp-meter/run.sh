#!/usr/bin/env bash
# Run in an activated ESP-IDF environment. Build only; never flash.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
src="$here/../../../../examples/water-meter"
case "$2" in
  esp32c3) isa=imc ;;
  esp32s31) isa=imafc ;;
  *) echo 'expected esp32c3 or esp32s31' >&2; exit 2 ;;
esac
mkdir -- "$3"
out=$(cd "$3" && pwd)
"$1" build "$src/main.ts" --mode static --emit staticlib --native-services \
    --target "riscv32$isa-unknown-none-elf" --out "$out/app" --locked --offline
cp "$here/CMakeLists.txt" "$here/sdkconfig.defaults" "$out/"
cp -R "$here/main" "$out/"
cp "$src/host.c" "$out/main/"
cd "$out"
idf.py -DIDF_TARGET="$2" -DEMBEDTS_APP="$out/app" build
elf=build/embedts_meter.elf
riscv32-esp-elf-size "$elf"
riscv32-esp-elf-nm -C "$elf" > symbols.txt
grep -q ' embedts_app_start$' symbols.txt
grep -q ' embedts_ext_' symbols.txt
if grep -Ei 'lvgl|[[:space:]]lv_|embedts_ui|::view_wire::|::sdk::(view|scene)::|request_view' symbols.txt; then
    echo 'unexpected display symbol' >&2
    exit 1
fi
