# KinVault

**An on-chain household USDC allowance vault on Stellar Soroban where household members independently withdraw funds against administrator-configured rolling spending limits.**

---

## What Problem Does KinVault Solve?

Families and diaspora households frequently fund recurring expenses (tuition, groceries, healthcare, transit) across multiple recipients. Sending ad-hoc transfers creates manual coordination overhead, while sharing a single wallet or sending a lump sum removes spending guardrails.

KinVault lets a household administrator fund one shared SEP-41 token vault (e.g., Stellar USDC) and configure per-member rolling withdrawal caps. Each member keeps their own Stellar wallet and withdraws directly on-chain whenever needed—without waiting for manual approval—while Soroban enforces rolling spending limits, per-member pauses, emergency vault freezes, and backed bonus reservations.

## Why Stellar & Soroban?

- **Native low-fee stablecoin rails (SEP-41 / USDC):** Small recurring household withdrawals ($10–$100) are economically viable only with sub-cent settlement fees and ~5-second finality.
- **Deterministic on-chain enforcement:** Rolling period resets (`env.ledger().timestamp()`), per-member authorization (`member.require_auth()`), and backed bonus solvency checks run directly in Soroban rather than a custodial backend.
- **Independent member wallets:** Household members sign their own withdrawals via Freighter or Stellar CLI without sharing admin keys.

## What the Current Implementation Actually Does

### Soroban Smart Contract (`contracts/kinvault` — `soroban-sdk 29.0.1`)
- **Vault lifecycle:** `init`, `fund` (any account may contribute), `vault_balance`, `get_vault`, `get_summary`, `available_for_admin_withdraw`, `admin_withdraw`, `transfer_admin`, `set_frozen`.
- **Member lifecycle:** `set_member`, `remove_member` (prunes both persistent record and instance `MemberList`, and releases unspent bonus reservations), `update_cap`, `update_member_label`, `set_member_paused`, `list_members`, `is_member`, `member_count`, `next_reset_timestamp`, `remaining_allowance`.
- **Rolling withdrawals & backed bonuses:** `withdraw` enforces freeze/pause guards, resets elapsed rolling periods deterministically, consumes period cap before `bonus_balance`, updates reserved bonus accounting, extends both persistent and instance storage TTLs, and emits typed `#[contractevent]` records.
- **Financial policy (Option A — Shared-Pool Permissions + Backed Reserved Bonuses):** Rolling caps are shared-pool spending permissions (not per-member escrow); bonuses are backed obligations (`release_bonus` checks vault liquidity and `admin_withdraw` cannot sweep reserved bonuses).
- **Automated tests:** 26 Rust tests covering lifecycle, membership consistency, TTL renewal, Option A solvency, arithmetic overflow guards, 13 negative & cross-actor authorization tests, SEP-41 transfer failure atomicity, and a 200-step state-machine invariant test.

### Web Application (`web/` — Next.js 15 / React 19 / TypeScript)
- Connects to Freighter (`web/src/lib/wallet.ts`), reads live on-chain vault and member state via Soroban RPC simulation with `scValToNative` decoding (`web/src/lib/soroban.ts`), and submits signed transactions (`init`, `fund`, `set_member`, `set_member_paused`, `release_bonus`, `remove_member`, `set_frozen`, `withdraw`, `admin_withdraw`) with `getTransaction` confirmation polling and decoded `VaultError` feedback.
- Contains zero simulated balances or hardcoded placeholder addresses.

## How to Run & Verify Locally

### Prerequisites
- Rust toolchain with `wasm32v1-none` target and `clippy`
- Stellar CLI `v25.2.0+` (verified locally with `stellar 28.1.0`)
- Node.js `v22+` and `npm`

### Single-Command Local Verification
```bash
./scripts/verify-all.sh
```
This runs:
1. `cargo test` (26 Soroban contract & invariant tests)
2. `cargo clippy --all-targets -- -D warnings`
3. `./scripts/build-wasm.sh` (`stellar contract build` + SHA-256)
4. `node --test web/src/lib/*.test.mjs` (7 web unit tests)
5. `npm --prefix web run typecheck` and `npm --prefix web run build` (when `web/node_modules` is installed via `cd web && npm install`)

### Run the Web App
```bash
cp web/.env.example web/.env.local
# Set NEXT_PUBLIC_KINVAULT_CONTRACT_ID and NEXT_PUBLIC_USDC_TOKEN_ID
cd web && npm install && npm run dev
```

### Reproducible Testnet Demonstration Script
```bash
cp .env.example .env
# Populate STELLAR_ADMIN_SOURCE, STELLAR_MEMBER1_SOURCE, STELLAR_MEMBER2_SOURCE, STELLAR_TOKEN_ID
./scripts/demo-testnet.sh
```

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Contract state, authorization, solvency model, TTL lifecycle, and frontend RPC path
- [docs/SECURITY.md](docs/SECURITY.md) — Threat model, financial invariants, admin privileges, and token assumptions
- [docs/EVIDENCE.md](docs/EVIDENCE.md) — Reviewer verification guide, commands, WASM hash, and current CI/Testnet status
- [docs/KNOWN_LIMITATIONS.md](docs/KNOWN_LIMITATIONS.md) — Explicit trust assumptions, unsupported features, and production caveats
- [docs/DIFFERENTIATION_AND_VALIDATION.md](docs/DIFFERENTIATION_AND_VALIDATION.md) — Comparison with adjacent Stellar concepts and external validation brief
- [CONTRIBUTING.md](CONTRIBUTING.md) — Development setup and contributor runway

## License

Dual-licensed under `Apache-2.0 OR MIT`.
