#!/usr/bin/env bash
# Exercise registry packages, never the engine checkout or a [patch] override.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
device=$(python3 -c 'import tomllib; print(tomllib.load(open("crates/device/Cargo.toml", "rb"))["package"]["version"])')
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git archive HEAD rust-toolchain.toml packages/sdk examples/headless tests/integration/headless | tar -xf - -C "$work"
echo '{"sdk":"packages/sdk"}' > "$work/embedts.workspace.json"
cd "$work"
export CARGO_TARGET_DIR="$work/target"
for mode in default scope; do
  flags=(--locked --debug --root "$work/$mode")
  if [[ $mode == scope ]]; then flags+=(--features scope); fi
  cargo install embedts-builder --registry crates-io --version "=$version" "${flags[@]}"
  "$mode/bin/embedts" --version | python3 -c 'import json,sys; assert json.load(sys.stdin)["version"] == sys.argv[1]' "$version"
  "$mode/bin/embedts" init "$mode-app" --template native --sdk "$work/packages/sdk"
  "$mode/bin/embedts" check "$mode-app/scripts/main.ts"
done

cd tests/integration/headless
python3 - "$device" "$version" <<'PY'
from pathlib import Path
import sys
p = Path('Cargo.toml')
text = p.read_text()
for name in ('device', 'runtime', 'builder'):
    version = sys.argv[1 if name == 'device' else 2]
    text = text.replace(f'path = "../../../crates/{name}"', f'version = "={version}"')
if 'path =' in text or '[patch' in text:
    raise ValueError('unexpected local dependency')
p.write_text(text)
PY
cargo update --workspace
cargo tree --locked > dependencies.txt
if grep -E 'serialport |rs_lvgl|embedts-ui-rslvgl' dependencies.txt; then exit 1; fi
cargo test --locked
cargo run --locked | grep -F 'elapsed=25 pressed=true'
