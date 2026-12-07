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
TOKEN_ID="${STELLAR_TOKEN_ID:?Set STELLAR_TOKEN_ID to the Testnet SEP-41 token contract ID}"
ADMIN_ADDR="${STELLAR_ADMIN_ADDRESS:-$(stellar keys address "$SOURCE_IDENTITY")}"
WASM_PATH="${CARGO_TARGET_DIR:-target}/wasm32v1-none/release/kinvault.wasm"

echo "Building the locked KinVault release WASM..."
./scripts/build-wasm.sh

if [ ! -f "$WASM_PATH" ]; then
  echo "Error: compiled WASM not found at $WASM_PATH" >&2
  exit 1
fi

echo "Deploying and atomically initializing KinVault WASM to Stellar $NETWORK as $SOURCE_IDENTITY..."
CONTRACT_ID=$(stellar contract deploy \
  --wasm "$WASM_PATH" \
  --source "$SOURCE_IDENTITY" \
  --network "$NETWORK" \
  -- \
  --admin "$ADMIN_ADDR" \
  --token "$TOKEN_ID")

echo "Deployed and initialized KinVault Contract ID: $CONTRACT_ID"
echo "Admin: $ADMIN_ADDR"
echo "Token: $TOKEN_ID"
echo "Verify admin and token via get_summary before funding this instance."
echo "Set NEXT_PUBLIC_KINVAULT_CONTRACT_ID=$CONTRACT_ID in web/.env.local"
