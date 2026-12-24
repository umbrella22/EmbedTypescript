#!/usr/bin/env bash
# Host only. Keep generated apps and reference frames separate between modes.
set -eu
cd "$(dirname "$0")"
root=$PWD
if [ ! -f board/app/src/lib.rs ]; then
  echo 'Export first with bash tsx/export.sh or select PFD_SOURCE=sensors or gallery' >&2
  exit 1
fi
mkdir -p board/out
features=tsx
mode=replay
if grep -q '"pfd.gallery"' board/app/capabilities.json; then
  mode=gallery
  features=gallery
  python3 tools/gallery_font.py
elif grep -q '"pfd.snapshot"' board/app/capabilities.json; then
  mode=sensors
fi
cargo test --manifest-path native/Cargo.toml --release --locked --offline --features tiled-transfer --lib --test gallery -- --test-threads=1
cargo run --manifest-path native/Cargo.toml --release --locked --offline
cd board
# Different exports share the package identity embedts-app 0.1.0.
# Never reuse another entry point's host artifact, even in a shared cache.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}/host-$mode"
export LVGL_EXTRA_C_DIR="$root/board/raster"
cargo test --features "$features" --release --locked --offline --lib -- --test-threads=1
if [ "$mode" = gallery ]; then
  cargo run --features "$features" --release --locked --offline >out/gallery.log
  python3 ../tools/gallery.py --host out/gallery.log >&2
  cat out/gallery.log
else
  cargo run --features "$features" --release --locked --offline
fi
