#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

NETWORK="${STELLAR_NETWORK:-testnet}"
if [[ "$NETWORK" != testnet ]]; then
  echo "This script only supports Stellar Testnet." >&2
  exit 2
fi
SOURCE_IDENTITY="${STELLAR_SOURCE:?Set STELLAR_SOURCE to the intended Testnet identity}"
WASM_PATH="${CARGO_TARGET_DIR:-target}/wasm32v1-none/release/kinvault.wasm"

echo "Building the locked KinVault release WASM..."
./scripts/build-wasm.sh

if [ ! -f "$WASM_PATH" ]; then
  echo "Error: compiled WASM not found at $WASM_PATH" >&2
  exit 1
fi

echo "Deploying KinVault WASM to Stellar $NETWORK as $SOURCE_IDENTITY..."
CONTRACT_ID=$(stellar contract deploy \
  --wasm "$WASM_PATH" \
  --source "$SOURCE_IDENTITY" \
  --network "$NETWORK")

echo "Deployed KinVault Contract ID: $CONTRACT_ID"
echo "Verify the administrator and token after initialization before funding this instance."
echo "Set NEXT_PUBLIC_KINVAULT_CONTRACT_ID=$CONTRACT_ID in web/.env.local"
