# Contributing to KinVault

Thank you for your interest in contributing to KinVault.

> **Note on Drips Wave:** Repository approval and adding issues to a Drips Wave Program are separate stages. The contributor tasks below represent real, technically valuable engineering work for KinVault regardless of any grant or Wave program.

---

## Development Setup

### Prerequisites
- Rust 1.95.0 with `wasm32v1-none`, Clippy and rustfmt:
  ```bash
  rustup toolchain install 1.95.0 --profile minimal --target wasm32v1-none --component clippy --component rustfmt
  export RUSTUP_TOOLCHAIN=1.95.0
  ```
- Stellar CLI 28.1.0:
  ```bash
  cargo install --locked stellar-cli --version 28.1.0
  ```
- Node.js 22.23.5 with npm

### Verify Your Local Setup
```bash
./scripts/verify-all.sh
```

---

## High-Signal Contributor Tasks

### 1. Two-Step Admin Ownership Transfer (`propose_admin` / `accept_admin`)
- **Problem:** `transfer_admin(new_admin)` currently transfers vault administration in a single transaction. A mistyped address permanently locks admin controls.
- **Expected Outcome:** Add a two-step `propose_admin(pending_admin)` + `accept_admin()` flow (requiring `pending_admin.require_auth()`) with `AdminProposed` event, while keeping clear documentation of migration/interface impact.
- **Code Area:** `contracts/kinvault/src/lib.rs`, `types.rs`, `events.rs`, `test.rs`.
- **Acceptance Criteria:** Unit & negative auth tests proving only `admin` can propose, only `pending_admin` can accept, non-pending addresses fail with Auth error, and previous admin loses privileges only after acceptance.
- **Difficulty:** Medium
- **Dependencies:** None

### 2. Custom Failing / Non-Standard SEP-41 Token Integration Tests
- **Problem:** Current token failure tests cover insufficient balance on Stellar's built-in SAC, but do not test a mock SEP-41 contract that traps mid-transfer on `withdraw` and `admin_withdraw`.
- **Expected Outcome:** Add a test-only mock SEP-41 token contract in `contracts/kinvault/src/test.rs` that can be toggled to fail transfers, verifying atomic rollback of `withdrawn_in_period`, `bonus_balance`, `total_withdrawn`, `total_admin_withdrawn`, and `total_reserved_bonuses`.
- **Code Area:** `contracts/kinvault/src/test.rs`.
- **Acceptance Criteria:** Tests prove zero state mutation when token `transfer` fails during `fund`, `withdraw`, and `admin_withdraw`; `cargo test` and `cargo clippy --all-targets -- -D warnings` pass.
- **Difficulty:** Medium
- **Dependencies:** None

### 3. Storage TTL Inspection & Automated Renewal Helper
- **Problem:** Soroban persistent entries expire after `TTL_EXTEND_TO` (200,000 ledgers) of inactivity. Administrators currently have no read-only UI indicator or script to inspect remaining TTLs.
- **Expected Outcome:** Add a CLI script or RPC helper in `web/src/lib/soroban.ts` that queries ledger entry TTLs via Soroban RPC `getLedgerEntries` and warns when a vault or member entry is approaching expiration.
- **Code Area:** `web/src/lib/soroban.ts`, `scripts/`.
- **Acceptance Criteria:** Script/helper parses real `liveUntilLedgerSeq` from Soroban RPC, displays remaining ledgers/days, and includes unit tests with fixture RPC responses.
- **Difficulty:** Medium
- **Dependencies:** Deployed Testnet contract ID

### 4. `@stellar/freighter-api` Package Integration & Wallet E2E Tests
- **Problem:** `web/src/lib/wallet.ts` currently interacts with `window.freighterApi` directly without depending on the official `@stellar/freighter-api` npm package or automated Playwright UI tests.
- **Expected Outcome:** Integrate `@stellar/freighter-api` cleanly and add Playwright tests covering wallet connection states, decoded `VaultError` alerts, and form validation.
- **Code Area:** `web/package.json`, `web/src/lib/wallet.ts`, `web/src/app/page.tsx`.
- **Acceptance Criteria:** `npm run typecheck`, `npm test`, `npm run build`, and Playwright tests pass in CI.
- **Difficulty:** Medium
- **Dependencies:** `web/node_modules` installed

### 5. Event Indexer / On-Chain Activity Feed from Soroban RPC `getEvents`
- **Problem:** The `On-Chain Receipts` tab currently shows only transactions submitted during the current browser session.
- **Expected Outcome:** Query Soroban RPC `getEvents` for the active KinVault contract ID to display historical `VaultFunded`, `AllowanceWithdrawn`, `BonusReleased`, `MemberPauseChanged`, and `VaultFreezeChanged` events with ledger numbers and timestamps.
- **Code Area:** `web/src/lib/soroban.ts`, `web/src/app/page.tsx`.
- **Acceptance Criteria:** Decodes typed `#[contractevent]` topics/data from real RPC responses with unit tests and graceful error handling.
- **Difficulty:** Medium–Hard
- **Dependencies:** Deployed Testnet contract ID
