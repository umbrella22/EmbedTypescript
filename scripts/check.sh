#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# The CLI runs Cargo in its cache, outside the checkout's rust-toolchain.toml.
if command -v rustup >/dev/null && [[ -z "${RUSTUP_TOOLCHAIN:-}" ]]; then
  RUSTUP_TOOLCHAIN=$(rustup show active-toolchain | cut -d' ' -f1)
  export RUSTUP_TOOLCHAIN
fi
cargo fmt --all --check
cargo test --workspace --locked --offline
cargo build -p embedts-builder --locked --offline
(
  cd tests/integration/headless
  cargo fmt --all --check
  cargo test --locked --offline
)
(
  cd crates/ui-rslvgl
  cargo fmt --all --check
  cargo test --locked --offline
  cargo test --locked --offline --features escope
)
(
  cd tests/integration/ui-host
  cargo fmt --all --check
  cargo test --locked --offline
)
export EMBEDTS_TEST_COMPILER
EMBEDTS_TEST_COMPILER="$(cargo metadata --format-version=1 --no-deps --locked --offline | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"] + "/debug/embedts")')"
export EMBEDTS_BIN="$EMBEDTS_TEST_COMPILER"
python3 -m unittest discover -s tests/integration -p 'test_*.py'
pnpm test
pnpm typecheck
pnpm check:apps
