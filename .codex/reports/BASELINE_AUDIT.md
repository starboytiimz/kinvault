# KinVault — Stage 0 Baseline Audit

**Audit Date:** 2026-12-01  
**Repository:** `git@github-timi:starboytiimz/kinvault.git` (`/home/mxr/timi/kinvault`)  
**Branch:** `main` (`main...origin/main`)  
**Commit SHA:** `1b588055aec1f09eaa05447d20545cddbb6e42a6`  
**Working Tree State:** Clean at audit start (no uncommitted changes or untracked files).

---

## 1. Environment & Toolchain Inventory

| Component | Observed Version / State |
|---|---|
| `rustc` | `1.95.0 (59807616e 2026-04-14)` |
| `cargo` | `1.95.0 (f2d3ce0bd 2026-03-21)` |
| Installed Rust targets | `x86_64-unknown-linux-gnu`, `wasm32-unknown-unknown`, `wasm32v1-none` |
| `stellar` CLI | `28.1.0 (c0f4d0da891bbf214c08b8c5035ae6db80e9a3bd)` (`stellar-xdr 28.0.0`) |
| `soroban-sdk` | `29.0.1` (`Cargo.toml` workspace dependency) |
| `node` / `npm` | `v22.23.5` / `10.9.9` |
| `web/` dependencies | `next ^15.1.0`, `react ^19.0.0`, `@stellar/stellar-sdk ^13.1.0`, `typescript ^5.7.0` — **`web/node_modules` not installed; no lockfile present** |

---

## 2. Baseline Build & Test Results

| Check | Command | Result | Details |
|---|---|---|---|
| Contract unit tests | `cargo test` | **PASS** (10/10) | 7 functional + 3 `#[should_panic]` auth-failure tests passed in `0.09s` (cold compile `1m 25s`). |
| CI WASM release build | `cargo build --manifest-path contracts/kinvault/Cargo.toml --target wasm32v1-none --release` | **FAIL** (exit 101) | `soroban-sdk v29.0.1` build script aborts: `error: soroban-sdk requires stellar-cli v25.2.0+ to build a contract. To fix, build with 'stellar contract build' using stellar-cli v25.2.0+.` |
| Stellar CLI WASM build | `stellar contract build` | **PASS** | Produced `target/wasm32v1-none/release/kinvault.wasm` (`16390` bytes optimized, SHA-256 `874ff168e0d362a13353334fd146c36174a529bfe9195ab25c6a86b37701dfaa`, 21 exported functions). |
| Web Node tests | `node --test web/src/lib/*.test.mjs` | **PASS** (3/3) | **Superficial:** `soroban.test.mjs` and `ui.test.mjs` only do `fs.readFileSync().includes(...)`; `kinvault.test.mjs` duplicates a 5-line inline function instead of importing `kinvault.ts`. |
| Web typecheck / build | `npm run typecheck` / `npm run build` | **NOT RUN** | `web/node_modules` is not installed; no `web/package-lock.json`. |
| Hosted CI status | `gh run list --repo starboytiimz/kinvault --limit 5` | **BLOCKED IN SANDBOX** | `gh` exited with code 4 (unauthenticated / no network inside sandbox). However, `.github/workflows/ci.yml` runs the exact failing `cargo build ... --target wasm32v1-none --release` command confirmed to fail locally above. |

---

## 3. End-to-End Action Trace (Frontend → Contract)

Tracing each core user action in the current codebase:

| User Action | Frontend Trigger (`web/src/app/page.tsx`) | Wallet & Signing | RPC / Contract Execution | Actual State Effect |
|---|---|---|---|---|
| **Connect wallet** | `WalletConnectBar` calls `connectFreighterWallet("TESTNET")` | Uses legacy `window.freighterApi.getPublicKey()` (not `@stellar/freighter-api`). | None | Stores `session` **locally inside `WalletConnectBar` only** — `page.tsx` never receives the connected public key and always uses hardcoded `"GADMIN...HOUSEHOLD"`. |
| **Initialize vault** | **Missing from UI** | N/A | N/A | Cannot initialize a vault from the frontend. |
| **Fund vault** | `handleFundVault` | Not called on submit | Not called on submit | Immediately adds to fake local `vaultBalance` (`1250n` initial) using floating-point `Math.round(Number(...) * 1e7)`. Queues a `ContractCallSpec` with invalid `sourceAccount: "GADMIN...HOUSEHOLD"`. |
| **Add / configure member** | `handleAddMember` | Not called on submit | Not called on submit | Immediately appends to local `members` array (with fake address fallback `GNEW...FAMILY`). Queues a `ContractCallSpec` with invalid `sourceAccount`. |
| **Pause / unpause member** | **Missing from UI and `soroban.ts`** | N/A | N/A | Cannot pause or unpause a member from the frontend. |
| **Remove member / update cap / admin withdraw** | **Missing from UI and `soroban.ts`** | N/A | N/A | Cannot perform these operations from the frontend. |
| **Release bonus** | `handleReleaseBonus` | Not called on submit | Not called on submit | Immediately mutates local `bonusBalanceStroops` by hardcoded `+$15`. Queues `ContractCallSpec` with invalid `sourceAccount`. |
| **Freeze / unfreeze vault** | `handleToggleFreeze` | Not called on submit | Not called on submit | Immediately flips local `frozen` boolean. Queues `ContractCallSpec` with invalid `sourceAccount`. |
| **Member withdraw** | `handleMemberWithdraw` | Not called on submit | Not called on submit | Immediately mutates local `vaultBalance` and `withdrawnInPeriodStroops` (ignores bonus consumption and period reset in local state!). Queues `ContractCallSpec` with fake truncated member address (`GB5X7K2M...TUITION`). |
| **Broadcast via Freighter** | Receipts tab button -> `submitContractCall` | Calls `window.freighterApi.signTransaction` | Calls `server.getAccount` -> `prepareTransaction` -> `sendTransaction` | **Fails in practice** because `sourceAccount` and args are fake truncated strings; also returns `PENDING` immediately without polling `getTransaction` for on-chain `SUCCESS`/`FAILED`. |
| **Sync RPC** | Header `Sync RPC` button -> `fetchVaultSummaryRpc` | None (read-only) | Simulates `get_summary()` using `sourceAccount: "GADMIN...HOUSEHOLD"` | **Fails in practice** due to invalid `sourceAccount`; even if it succeeded, `page.tsx` **discards `rawScVal`** and never updates `vaultBalance`, `frozen`, or `members` from on-chain state. |

**Conclusion on Frontend:** Every financial action in `web/src/app/page.tsx` is a local state simulation with fake initial balances/members (`$1,250.00`, `GB5X7K2M...TUITION`, `GD9K3P8Q...GROCERIES`). No real end-to-end Soroban contract workflow functions in the current frontend.

---

## 4. Confirmed Defects

### Critical / High — Smart Contract (`contracts/kinvault/src/lib.rs`)

1. **C1 — Membership inconsistency on `remove_member` (`lib.rs:146-161`):**
   - `remove_member` deletes `DataKey::Member(member)` from persistent storage, **but never removes `member` from `DataKey::MemberList` in instance storage**.
   - **Impact:** After removal, `is_member(m)` returns `false` and `get_member(m)` returns `Err(MemberNotFound)`, yet `list_members()` still includes `m`, `member_count()` still counts `m`, and `get_summary().member_count` still counts `m`. Any caller iterating `list_members()` and calling `get_member()` will hit `MemberNotFound`.
2. **H1 — Missing storage TTL extensions across critical mutation paths (`lib.rs`):**
   - `withdraw` (lines 267-327) does **not** extend persistent TTL for `DataKey::Member(member)` and does **not** extend instance TTL — directly contradicting `README.md:12` and `docs/ARCHITECTURE.md:5`.
   - `release_bonus` (lines 226-247) and `set_member_paused` (lines 205-223) mutate persistent `DataKey::Member(member)` without extending either persistent or instance TTL.
   - `init` (lines 29-45), `fund` (lines 48-68), `remove_member` (lines 146-161), and `set_frozen` (lines 191-202) mutate instance storage without extending instance TTL.
   - `update_cap` (lines 409-433) and `update_member_label` (lines 446-466) extend persistent TTL but do not extend instance TTL.
   - **Impact:** Active vaults or active member allowance records can archive/expire on Soroban even while actively used.
3. **H2 — Unbacked bonuses and unrestricted `admin_withdraw` solvency risk (`lib.rs:226-247, 338-364`):**
   - `release_bonus` credits `allowance.bonus_balance` with no check against vault token balance and no tracking of total committed bonuses (`total_bonus_obligations` / `reserved_bonuses`).
   - `admin_withdraw` can sweep 100% of the contract's token balance even when members have approved, unwithdrawn bonuses or active period allowances.
   - `admin_withdraw` does not update `cfg.total_withdrawn` (nor a separate `total_admin_withdrawn` counter), making `VaultConfig` / `VaultSummary` accounting totals unable to reconcile with `current_balance`.
4. **H3 — Unchecked arithmetic in financial paths (`lib.rs:63, 243, 262-263, 298-299, 312-316, 321`):**
   - `cfg.total_deposited += amount`, `allowance.bonus_balance += bonus`, `period_rem + allowance.bonus_balance`, `allowance.withdrawn_in_period += ...`, and `cfg.total_withdrawn += amount` use unchecked `+`/`-` operators. With `overflow-checks = true`, overflow traps with an opaque panic instead of returning a typed `VaultError::ArithmeticOverflow` (or safe checked error).

### High — CI, Build & Scripts

5. **H4 — Broken CI WASM build and `scripts/build-wasm.sh` (`.github/workflows/ci.yml:18`, `scripts/build-wasm.sh:5`):**
   - Both run `cargo build --manifest-path contracts/kinvault/Cargo.toml --target wasm32v1-none --release`, which fails unconditionally with `soroban-sdk v29.0.1` (`soroban-sdk requires stellar-cli v25.2.0+ to build a contract`).
   - CI also runs zero web checks (no typecheck, lint, test, or Next.js build).
6. **H5 — Non-portable `scripts/verify-all.sh` (`scripts/verify-all.sh:7`):**
   - Hardcodes `export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/home/mxr/.cache/soroban29-target}"`, which points to a machine-specific user directory.
   - Does not run `npm run typecheck`, `npm run build`, or real frontend unit tests.

### High — Frontend (`web/`)

7. **H6 — Frontend is a local-state mockup with disconnected wallet & broken RPC calls (`web/src/app/page.tsx`, `web/src/lib/wallet.ts`, `web/src/lib/soroban.ts`):**
   - Hardcoded fake members, fake `$1,250.00` balance, hardcoded `"GADMIN...HOUSEHOLD"`, disconnected `WalletConnectBar`, immediate local state mutation before any transaction is signed/confirmed, no `getTransaction` confirmation polling, no `ScVal` decoding on `get_summary`/`list_members`/`get_member`, floating-point USDC-to-stroops conversion, missing `init` and `set_member_paused` controls, and legacy `window.freighterApi` usage.
   - `web/src/components/MemberWithdrawCard.tsx` is dead code.

### Medium — Contract Completeness, Security & Testing

8. **M1 — Insufficient authorization test coverage (`contracts/kinvault/src/test.rs`):**
   - Only 3 negative auth tests (`set_frozen`, `withdraw`, `transfer_admin`). Missing negative auth tests for `init`, `fund`, `set_member`, `remove_member`, `set_member_paused`, `release_bonus`, `admin_withdraw`, `update_cap`, `update_member_label`, and cross-actor tests (e.g., member A attempting to withdraw for member B, member attempting admin actions, old admin after `transfer_admin`).
9. **M2 — Incomplete event coverage and weak event testing (`contracts/kinvault/src/lib.rs`, `events.rs`, `test.rs`):**
   - `update_member_label` emits no event.
   - `AdminTransferred` does not record `old_admin`.
   - `test_contract_events_emitted_and_edge_case_validations` only checks `!events.is_empty()` without asserting event topics/payloads.
10. **M3 — Documentation inaccuracies (`README.md`, `docs/ARCHITECTURE.md`):**
    - `README.md` claims `withdraw` extends storage TTL (false) and implies the web app performs live interactive vault management (currently fake local state).
    - Missing required docs: `docs/SECURITY.md`, `docs/EVIDENCE.md`, `docs/KNOWN_LIMITATIONS.md`, `CONTRIBUTING.md`.

---

## 5. Financial Policy Questions to Resolve Explicitly in Stage 1

Before modifying contract accounting in Stage 1, the following financial semantics must be made explicit and coherent:

1. **Allowances vs. Bonuses & Solvency Model (Section 4C/4D):**
   - **Recommended Policy (Hybrid: Unreserved Rolling Permissions + Reserved Backed Bonuses):**
     - **Rolling period allowances (`cap_per_period`)** are **spending permissions** (rate limits on a shared household pool), NOT locked per-member escrow. Multiple household members share one pool (e.g., $500 vault funding two members with $300/week caps each), so `sum(caps)` may legitimately exceed `vault_balance`. If the vault lacks liquidity at withdrawal time, `withdraw` explicitly returns `VaultError::InsufficientVaultBalance` without mutating state.
     - **Bonuses (`bonus_balance`)** are **explicitly approved one-off obligations**. `release_bonus` MUST verify that `vault_balance >= total_reserved_bonuses + bonus` (preventing unbacked bonus creation), and `admin_withdraw` MUST NOT withdraw below `total_reserved_bonuses` (so the admin cannot rug already-approved bonuses). Removing a member releases their unspent `bonus_balance` back to unreserved vault liquidity.
     - **Accounting transparency:** Track `total_admin_withdrawn` (or clearly separate `total_member_withdrawn` vs `total_admin_withdrawn`) and `total_reserved_bonuses` in `VaultConfig` and `VaultSummary`, and expose `available_for_admin_withdraw()` / `reserved_bonuses` so solvency is always inspectable on-chain.
     - **Freeze behavior:** While `frozen == true`, member `withdraw` is blocked. Document explicitly whether `admin_withdraw` is allowed while frozen (emergency recovery) — allowing `admin_withdraw` of unreserved funds during emergency freeze is coherent if explicitly documented and tested; alternatively, disallowing it is also possible. (Recommendation: allow `admin_withdraw` of unreserved funds while frozen as emergency recovery, and document this clearly in `SECURITY.md`.)
2. **Admin transfer (`transfer_admin`):**
   - Keep `transfer_admin` authorized by `cfg.admin.require_auth()` (and reject no-op or emit `old_admin` + `new_admin`), and document the single-step admin transfer trust assumption in `SECURITY.md` and `KNOWN_LIMITATIONS.md` (or add a safe 2-step pending-admin option if desired without breaking existing interface).

---

## 6. Prioritized Repair Plan

| Stage | Scope | Key Deliverables |
|---|---|---|
| **Stage 1** | Financial correctness & contract security | Fix `remove_member` / `MemberList` consistency; fix TTL extension on all instance & persistent mutations; implement checked arithmetic (`VaultError::ArithmeticOverflow`); implement explicit bonus-reservation & `admin_withdraw` solvency rules + `total_admin_withdrawn` accounting; add `MemberLabelUpdated` event & `old_admin` in `AdminTransferred`; document financial model. |
| **Stage 2** | Behavior tests & invariant coverage | Comprehensive Rust test suite covering vault lifecycle, member lifecycle, rolling allowance boundaries, negative & cross-actor auth tests for every privileged entrypoint, TTL lifecycle tests, bonus/solvency invariants, SEP-41 token failure cases, and randomized/state-machine invariant testing. |
| **Stage 3** | Flagship frontend-to-contract workflow | Replace fake local state in `web/` with real Soroban RPC reads (`get_summary`, `list_members`, `get_member`, `remaining_allowance`) and real signed transactions (`init`, `fund`, `set_member`, `set_member_paused`, `release_bonus`, `set_frozen`, `withdraw`, `remove_member`, `admin_withdraw`) with `getTransaction` confirmation polling, modern Freighter integration, exact integer stroops parsing (no float math), clear error reporting, and real unit tests. |
| **Stage 4** | Current stack & CI repair | Fix `.github/workflows/ci.yml` to install Stellar CLI and run `stellar contract build`, `cargo test`, `cargo clippy`, and full web checks (`npm ci`, `typecheck`, `test`, `build`). Fix `scripts/build-wasm.sh` and `scripts/verify-all.sh` (remove hardcoded `/home/mxr/...` path). |
| **Stage 5** | Reproducible Testnet proof | Prepare repeatable, secret-free Testnet demo & verification script (`scripts/demo-testnet.sh`) + `.env.example`. Execute live Testnet proof only if authorized. |
| **Stage 6** | Documentation & reviewer evidence | Rewrite `README.md`, `docs/ARCHITECTURE.md`; author `docs/SECURITY.md`, `docs/EVIDENCE.md`, `docs/KNOWN_LIMITATIONS.md`, `CONTRIBUTING.md`. |
| **Stage 7** | Product differentiation & contributor runway | Document differentiation vs Stellar Parent Allowance Account / Smart Treasury / programmable vaults; document external validation brief and concrete contributor backlog. |
| **Stage 8** | Skeptical reviewer audit | Hostile audit against all 15 reviewer criteria; produce `.codex/reports/FINAL_REVIEW_READINESS.md`. |
