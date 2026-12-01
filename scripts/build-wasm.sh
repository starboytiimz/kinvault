#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if ! command -v stellar >/dev/null 2>&1; then
  echo "Error: stellar CLI (v25.2.0+) is required to build soroban-sdk v29 contracts." >&2
  echo "Install with: cargo install --locked stellar-cli --version 28.1.0" >&2
  exit 1
fi

echo "Building KinVault Soroban contract WASM via stellar contract build..."
stellar contract build

WASM_PATH="${CARGO_TARGET_DIR:-target}/wasm32v1-none/release/kinvault.wasm"
if [ -f "$WASM_PATH" ]; then
  echo "WASM ready at $WASM_PATH"
  sha256sum "$WASM_PATH"
fi
