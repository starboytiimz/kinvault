#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

# Reproducible Stellar Testnet flagship demonstration for KinVault.
# Requires pre-funded Stellar CLI identities (no private keys in this script).
# See .env.example for required environment variables.

NETWORK="${STELLAR_NETWORK:-testnet}"
ADMIN_SOURCE="${STELLAR_ADMIN_SOURCE:?Set STELLAR_ADMIN_SOURCE to a funded Stellar CLI identity}"
MEMBER1_SOURCE="${STELLAR_MEMBER1_SOURCE:?Set STELLAR_MEMBER1_SOURCE to a funded Stellar CLI identity}"
MEMBER2_SOURCE="${STELLAR_MEMBER2_SOURCE:?Set STELLAR_MEMBER2_SOURCE to a funded Stellar CLI identity}"
TOKEN_ID="${STELLAR_TOKEN_ID:?Set STELLAR_TOKEN_ID to a Testnet SEP-41 token contract ID (e.g. USDC SAC)}"

ADMIN_ADDR="$(stellar keys address "$ADMIN_SOURCE")"
MEMBER1_ADDR="$(stellar keys address "$MEMBER1_SOURCE")"
MEMBER2_ADDR="$(stellar keys address "$MEMBER2_SOURCE")"

echo "=== 1. Build Optimized WASM ==="
./scripts/build-wasm.sh
WASM_PATH="${CARGO_TARGET_DIR:-target}/wasm32v1-none/release/kinvault.wasm"
WASM_SHA256="$(sha256sum "$WASM_PATH" | awk '{print $1}')"
echo "Commit: $(git rev-parse HEAD)"
echo "WASM SHA-256: $WASM_SHA256"

echo "=== 2. Deploy KinVault to $NETWORK ==="
CONTRACT_ID="$(stellar contract deploy \
  --wasm "$WASM_PATH" \
  --source "$ADMIN_SOURCE" \
  --network "$NETWORK")"
echo "Deployed Contract ID: $CONTRACT_ID"

echo "=== 3. Initialize Vault ==="
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- \
  init --admin "$ADMIN_ADDR" --token "$TOKEN_ID"

echo "=== 4. Fund Vault with 200.0000000 tokens (2_000_000_000 stroops) ==="
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- \
  fund --from "$ADMIN_ADDR" --amount 2000000000

echo "=== 5. Configure Two Household Members ==="
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- \
  set_member --member "$MEMBER1_ADDR" --label "Tuition" --cap_per_period 600000000 --period_seconds 3600
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- \
  set_member --member "$MEMBER2_ADDR" --label "Groceries" --cap_per_period 1000000000 --period_seconds 3600

echo "=== 6. Member 1 Withdraws 40.0000000 (within 60 cap) ==="
stellar contract invoke --id "$CONTRACT_ID" --source "$MEMBER1_SOURCE" --network "$NETWORK" -- \
  withdraw --member "$MEMBER1_ADDR" --amount 400000000

echo "=== 7. Member 1 Attempts Over-Limit Withdrawal of 30.0000000 (MUST FAIL with #8 AllowanceExceeded) ==="
if stellar contract invoke --id "$CONTRACT_ID" --source "$MEMBER1_SOURCE" --network "$NETWORK" -- \
  withdraw --member "$MEMBER1_ADDR" --amount 300000000; then
  echo "ERROR: Over-limit withdrawal unexpectedly succeeded!" >&2
  exit 1
else
  echo "Confirmed: Over-limit withdrawal rejected on-chain."
fi

echo "=== 8. Admin Pauses Member 1 ==="
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- \
  set_member_paused --member "$MEMBER1_ADDR" --paused true

echo "=== 9. Paused Member 1 Attempts Withdrawal of 5.0000000 (MUST FAIL with #7 MemberPaused) ==="
if stellar contract invoke --id "$CONTRACT_ID" --source "$MEMBER1_SOURCE" --network "$NETWORK" -- \
  withdraw --member "$MEMBER1_ADDR" --amount 50000000; then
  echo "ERROR: Paused member withdrawal unexpectedly succeeded!" >&2
  exit 1
else
  echo "Confirmed: Paused member withdrawal rejected on-chain."
fi

echo "=== 10. Admin Unpauses Member 1 ==="
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- \
  set_member_paused --member "$MEMBER1_ADDR" --paused false

echo "=== 11. Member 1 Withdraws Remaining 20.0000000 (exhausts 60 cap) ==="
stellar contract invoke --id "$CONTRACT_ID" --source "$MEMBER1_SOURCE" --network "$NETWORK" -- \
  withdraw --member "$MEMBER1_ADDR" --amount 200000000

echo "=== 12. Independent State & Balance Verification ==="
echo "Vault Summary:"
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- get_summary
echo "Active Members:"
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- list_members
echo "Member 1 Record:"
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- get_member --member "$MEMBER1_ADDR"
echo "Member 1 Remaining Allowance:"
stellar contract invoke --id "$CONTRACT_ID" --source "$ADMIN_SOURCE" --network "$NETWORK" -- remaining_allowance --member "$MEMBER1_ADDR"
echo "Flagship Testnet proof completed for Contract ID: $CONTRACT_ID"
