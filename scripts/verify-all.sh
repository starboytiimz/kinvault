#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/home/mxr/.cache/soroban29-target}"

echo "1/3 Running KinVault Soroban contract unit & auth-failure tests..."
cargo test -j 2
rm -rf test_snapshots contracts/kinvault/test_snapshots

echo "2/3 Building optimized wasm32v1-none contract via stellar contract build..."
stellar contract build

echo "3/3 Running KinVault web allowance, Soroban RPC, and UI tests..."
node --test web/src/lib/*.test.mjs

echo "All KinVault verification checks passed."
