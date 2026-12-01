#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "1/5 Running KinVault Soroban contract unit, auth, TTL, and invariant tests..."
cargo test

echo "2/5 Running Cargo Clippy lints..."
cargo clippy --all-targets -- -D warnings

echo "3/5 Building optimized wasm32v1-none contract via stellar contract build..."
./scripts/build-wasm.sh

echo "4/5 Running KinVault web unit tests..."
node --test web/src/lib/*.test.mjs

echo "5/5 Running web TypeScript typecheck & Next.js production build..."
if [ -d "web/node_modules" ]; then
  npm --prefix web run typecheck
  npm --prefix web run build
else
  echo "WARNING: web/node_modules is not installed; skipping 'npm run typecheck' and 'npm run build'." >&2
  echo "Run 'cd web && npm install' and re-run ./scripts/verify-all.sh for full frontend build verification." >&2
fi

echo "KinVault verification script completed."
