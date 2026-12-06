#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if ! command -v stellar >/dev/null 2>&1; then
  echo "Install Stellar CLI 28.1.0 before building KinVault." >&2
  exit 1
fi

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"
wasm_dir="$CARGO_TARGET_DIR/wasm32v1-none/release"
WASM_PATH="$wasm_dir/kinvault.wasm"
mkdir -p "$wasm_dir"
build_output="$(mktemp -d "$wasm_dir/.kinvault-build.XXXXXXXX")"
trap 'rm -rf -- "$build_output"' EXIT

stellar contract build --locked --package kinvault --out-dir "$build_output"
if [[ ! -s "$build_output/kinvault.wasm" ]]; then
  echo "The Stellar build did not produce a release WASM." >&2
  exit 1
fi

mv -f -- "$build_output/kinvault.wasm" "$WASM_PATH"
echo "WASM ready at $WASM_PATH"
sha256sum "$WASM_PATH"
