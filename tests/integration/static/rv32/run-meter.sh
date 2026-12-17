#!/usr/bin/env bash
# Usage: ./run-meter.sh /path/to/embedts imc|imac|imafc /path/to/new-test-dir [json|native|c]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
src="$here/../../../../examples/water-meter"
pre=${RISCV_PREFIX:-riscv64-unknown-elf-}
case "$2" in imc|imac|imafc) ;; *) echo 'expected imc, imac or imafc' >&2; exit 2 ;; esac
abi=ilp32
if [[ $2 == imafc ]]; then abi=ilp32f; fi
bridge=(--locked)
features=(--locked)
emit=rust
case "${4:-json}" in
  json) ;;
  native) bridge+=(--native-services); features+=(--features native-services) ;;
  c) bridge+=(--native-services); emit=staticlib ;;
  *) echo 'expected json, native or c' >&2; exit 2 ;;
esac
isa=rv32$2
triple=riscv32$2-unknown-none-elf
mkdir -- "$3"
out=$(cd "$3" && pwd)
"$1" build "$src/main.ts" --mode static --emit "$emit" --target "$triple" \
  "${bridge[@]}" --offline --out "$out/app"
cd "$out"
if [[ $emit == staticlib ]]; then
  host=(-DMETER_FREESTANDING -Iapp "$src/host.c" app/libembedts_app.a)
else
  mkdir src
  cp "$here"/../rust/Cargo.{toml,lock} .
  cp "$src/host.rs" src/meter.rs
  cp "$here/meter.rs" src/lib.rs
  cat >> Cargo.toml <<'TOML'

[lib]
crate-type = ["staticlib"]

[profile.release]
panic = "abort"
lto = "fat"
opt-level = "s"
codegen-units = 1
TOML

  export CARGO_TARGET_DIR="$out/target"
  cargo build --release --offline --target "$triple" "${features[@]}"
  cargo tree --offline --target "$triple" "${features[@]}" --prefix none --format '{p}' > tree.txt
  if grep -Ei '^[^ ]*lvgl|^embedts-ui-' tree.txt; then
    echo 'unexpected display dependency' >&2
    exit 1
  fi
  host=("target/$triple/release/libfreedom_host.a")
fi
"${pre}gcc" -std=c11 -Wall -Wextra -Werror -Os -march="$isa" -mabi="$abi" \
  -ffreestanding -nostdlib -nostartfiles -fno-builtin -mno-relax -msmall-data-limit=0 \
  "$here/start.S" "$here/meter.c" "${host[@]}" \
  -Wl,--gc-sections,--no-relax -T "$here/ram.ld" -o meter.elf
"${pre}size" meter.elf
"${pre}nm" -C meter.elf > symbols.txt
if [[ $emit == staticlib ]]; then
  grep -q ' embedts_app_start$' symbols.txt
  grep -q ' embedts_ext_' symbols.txt
else
  grep -q ' meter_test$' symbols.txt
fi
if grep -Ei 'lvgl|[[:space:]]lv_|embedts_ui|::view_wire::|::sdk::(view|scene)::|request_view' symbols.txt; then
  echo 'unexpected display dependency or symbol' >&2
  exit 1
fi
spike --isa="$isa" -m1 meter.elf | tee run.txt
diff -u - <(head -3 run.txt) <<'LOG'
queued 12 L
retry next wake
queued 8 L
LOG
grep -Eq '^meter peak=[1-9][0-9]* live=0 arena_watermark=[1-9][0-9]* stack_watermark=[1-9][0-9]*$' run.txt
