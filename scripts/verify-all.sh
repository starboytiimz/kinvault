#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

verify_contract() {
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"
  if [[ "$CARGO_TARGET_DIR" != /* ]]; then
    CARGO_TARGET_DIR="$ROOT_DIR/$CARGO_TARGET_DIR"
  fi
  local wasm="$CARGO_TARGET_DIR/wasm32v1-none/release/kinvault.wasm"

  echo "Checking Rust formatting..."
  cargo fmt --all -- --check

  echo "Building the release contract..."
  ./scripts/build-wasm.sh

  echo "Running native and release-WASM contract tests..."
  KINVAULT_RELEASE_WASM="$wasm" cargo test --locked --workspace -- --include-ignored

  echo "Checking Clippy lints..."
  cargo clippy --locked --workspace --all-targets -- -D warnings
}

verify_web() {
  echo "Installing web dependencies from package-lock.json..."
  npm --prefix web ci

  echo "Checking the web app..."
  npm --prefix web run typecheck
  npm --prefix web test
  npm --prefix web run build
}

if (( $# > 1 )); then
  echo "Usage: $0 [all|contract|web]" >&2
  exit 2
fi
case "${1:-all}" in
  all)
    verify_contract
    verify_web
    ;;
  contract) verify_contract ;;
  web) verify_web ;;
  *)
    echo "Usage: $0 [all|contract|web]" >&2
    exit 2
    ;;
esac
