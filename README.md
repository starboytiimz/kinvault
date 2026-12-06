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
- **Rolling withdrawals and backed bonuses:** Members first draw from the unreserved shared pool within their period cap, then from their own backed bonus. The contract tracks cumulative bonus payouts separately and protects unpaid reservations during both member and administrator withdrawals.
- **Emergency recovery:** Freezing blocks member payouts. The administrator can still withdraw unreserved funds.
- **Automated tests:** Rust tests cover membership, bonus solvency, checked arithmetic, authorization failures, TTL renewal, exact event payloads and token transfer failures.

### Web Application (`web/` — Next.js 15 / React 19 / TypeScript)
- Connects through the Freighter extension SDK. Checks the wallet account and network before signing a transaction.
- Reads balances, reservations and member allowances from Soroban RPC. Builds and submits transactions, shows their status in receipts, and refreshes balances after confirmation.
- Requires a Stage 1 or newer contract for routine vault operations after initialization. Earlier deployments that still expose a readable summary can be inspected in read-only mode.


## How to Run & Verify Locally

### Prerequisites
- Rust 1.95.0 with the `wasm32v1-none` target, Clippy and rustfmt
- Stellar CLI 28.1.0
- Node.js 22.23.5 with npm

### Single-Command Local Verification
```bash
./scripts/verify-all.sh
```
The verifier builds the release contract, runs the native and release-WASM tests, and checks Rust formatting and Clippy. It installs web dependencies from the lockfile and runs TypeScript checks, web tests and the production build.

Run `./scripts/verify-all.sh contract` or `./scripts/verify-all.sh web` to match a single CI job. The contract build defaults to `target/` and honors `CARGO_TARGET_DIR`.

### Run the Web App
```bash
cp web/.env.example web/.env.local
# Set NEXT_PUBLIC_KINVAULT_CONTRACT_ID and NEXT_PUBLIC_USDC_TOKEN_ID
cd web && npm ci && npm run dev
```

### Reproducible Testnet Demonstration Script
```bash
cp .env.example .env
# Populate STELLAR_ADMIN_SOURCE, STELLAR_MEMBER1_SOURCE, STELLAR_MEMBER2_SOURCE, STELLAR_TOKEN_ID
./scripts/demo-testnet.sh
```

## Documentation

- [docs/ACCOUNTING_MODEL.md](docs/ACCOUNTING_MODEL.md) — Financial variables, payout rules and invariants
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Contract state, authorization, solvency model, TTL lifecycle, and frontend RPC path
- [docs/SECURITY.md](docs/SECURITY.md) — Threat model, financial invariants, admin privileges, and token assumptions
- [docs/EVIDENCE.md](docs/EVIDENCE.md) — Verification commands and historical CI and Testnet evidence
- [docs/KNOWN_LIMITATIONS.md](docs/KNOWN_LIMITATIONS.md) — Explicit trust assumptions, unsupported features, and production caveats
- [docs/DIFFERENTIATION_AND_VALIDATION.md](docs/DIFFERENTIATION_AND_VALIDATION.md) — Comparison with adjacent Stellar concepts and external validation brief
- [CONTRIBUTING.md](CONTRIBUTING.md) — Development setup and contributor runway

## License

Dual-licensed under `Apache-2.0 OR MIT`.
