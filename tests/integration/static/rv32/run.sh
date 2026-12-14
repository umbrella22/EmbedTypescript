#!/usr/bin/env bash
# Usage: ./run.sh /path/to/rv32-staticlib-bundle /path/to/new.elf
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
pre=${RISCV_PREFIX:-riscv64-unknown-elf-}
"${pre}gcc" -std=c11 -Wall -Wextra -Werror -Os -march=rv32imac -mabi=ilp32 \
  -ffreestanding -nostdlib -nostartfiles -fno-builtin -mno-relax -msmall-data-limit=0 \
  -I"$1" "$here/start.S" "$here/firmware.c" "$1/libembedts_app.a" \
  -Wl,--gc-sections,--no-relax -T "$here/ram.ld" -o "$2"
"${pre}size" "$2"
spike --isa=rv32imac -m1 "$2"
