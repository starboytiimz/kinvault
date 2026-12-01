# KinVault Architecture

## 1. System Overview

KinVault consists of two components:

1. **Soroban Smart Contract (`contracts/kinvault`)**: Enforces vault custody, rolling member withdrawal limits, backed bonus reservations, member pauses, emergency vault freezes, and administrative controls on Stellar.
2. **Web Client (`web/`)**: A Next.js 15 / React 19 TypeScript application that reads on-chain contract state via Soroban RPC simulation (`scValToNative`) and submits Freighter-signed transactions with `getTransaction` confirmation polling.

---

## 2. On-Chain Storage Model (`contracts/kinvault/src/types.rs`)

### Instance Storage
- `DataKey::Config` -> `VaultConfig`:
  - `admin: Address` — Household administrator controlling configuration and emergency controls.
  - `token: Address` — SEP-41 token contract ID (e.g., Stellar USDC SAC).
  - `frozen: bool` — Global emergency halt flag for member withdrawals.
  - `total_deposited: i128` — Cumulative token units deposited via `fund()`.
  - `total_withdrawn: i128` — Cumulative token units withdrawn by members via `withdraw()`.
  - `total_admin_withdrawn: i128` — Cumulative unreserved token units reclaimed via `admin_withdraw()`.
  - `total_reserved_bonuses: i128` — Sum of `bonus_balance` across all currently active members.
- `DataKey::MemberList` -> `Vec<Address>`:
  - Active member address registry kept strictly synchronized with persistent `DataKey::Member(Address)` entries on `set_member` and `remove_member`.

### Persistent Storage
- `DataKey::Member(Address)` -> `MemberAllowance`:
  - `member: Address`
  - `label: String`
  - `cap_per_period: i128` — Rolling spending cap in smallest token units (e.g., 7-decimal stroops for USDC).
  - `period_seconds: u64` — Rolling window length (`>= 3600` seconds).
  - `period_start: u64` — Ledger Unix timestamp when the current rolling window began.
  - `withdrawn_in_period: i128` — Amount withdrawn from the current rolling window.
  - `bonus_balance: i128` — Approved one-off bonus credits backed by vault balance.
  - `paused: bool` — Per-member withdrawal pause flag.

---

## 3. Financial Model (Option A: Shared-Pool Permissions + Backed Reserved Bonuses)

- **Rolling Allowances (`cap_per_period`)** are **withdrawal permissions** on a shared household pool, not locked per-member escrow. Multiple household members may have caps whose sum exceeds the current vault balance. If liquidity is insufficient at withdrawal time, `withdraw()` fails cleanly with `VaultError::InsufficientVaultBalance` (`#9`) without mutating state.
- **Bonuses (`bonus_balance`)** are **backed obligations**:
  - `release_bonus(member, bonus)` requires `vault_balance >= total_reserved_bonuses + bonus`, returning `VaultError::InsufficientVaultBalance` (`#9`) otherwise.
  - `withdraw(member, amount)` consumes rolling period remainder first, then `bonus_balance`, decrementing `total_reserved_bonuses` by the exact bonus portion consumed.
  - `admin_withdraw(amount)` is capped at `max(0, vault_balance - total_reserved_bonuses)`, returning `VaultError::InsufficientUnreservedBalance` (`#11`) if an admin attempts to sweep funds reserved for active member bonuses.
  - `remove_member(member)` releases the removed member's unspent `bonus_balance` from `total_reserved_bonuses`.
- **Units:** Every `i128` amount is in the SEP-41 token's smallest integer unit (for 7-decimal Stellar USDC, `1.00 USDC = 10_000_000`). No floating-point arithmetic is used in contract or frontend parsing.

---

## 4. Rolling Period Calculation

At ledger timestamp `now = env.ledger().timestamp()`:
- If `now >= period_start.saturating_add(period_seconds)`:
  - The period has elapsed. In `withdraw()`, `period_start` resets to `now` and `withdrawn_in_period` resets to `0`.
  - In `remaining_allowance()`, effective used amount is treated as `0`.
- Otherwise, `period_rem = if cap_per_period > used { cap_per_period - used } else { 0 }`.
- Total withdrawable is `period_rem.checked_add(bonus_balance)`.
- Lowering `cap_per_period` via `update_cap` below `withdrawn_in_period` clamps `period_rem` to `0` without underflow while preserving `bonus_balance`.

---

## 5. Authorization Matrix

| Entrypoint | Required Auth | Notes |
|---|---|---|
| `init(admin, token)` | `admin.require_auth()` | Rejects double-init (`#1`) and `token == current_contract_address()` (`#12`). |
| `fund(from, amount)` | `from.require_auth()` | Any account (admin or family member/relative) can fund the vault. |
| `set_member`, `remove_member`, `set_frozen`, `set_member_paused`, `release_bonus`, `update_cap`, `update_member_label`, `admin_withdraw`, `transfer_admin` | `cfg.admin.require_auth()` | Enforced by Soroban host auth; unauthorized callers trap with `Error(Auth, InvalidAction)`. |
| `withdraw(member, amount)` | `member.require_auth()` | Only the member's own wallet can withdraw their allowance. |
| `get_vault`, `get_member`, `vault_balance`, `available_for_admin_withdraw`, `remaining_allowance`, `list_members`, `get_summary`, `next_reset_timestamp`, `is_member`, `member_count` | None (read-only) | Inspectable via Soroban RPC simulation. |

---

## 6. Storage TTL Lifecycle

Constants in `contracts/kinvault/src/lib.rs`:
- `TTL_THRESHOLD = 50_000` ledgers (~2.9 days at ~5s/ledger)
- `TTL_EXTEND_TO = 200_000` ledgers (~11.5 days at ~5s/ledger)

Every mutating entrypoint extends instance storage TTL (`extend_instance_ttl`), and every entrypoint creating or mutating a `DataKey::Member(Address)` record (`set_member`, `set_member_paused`, `release_bonus`, `withdraw`, `update_cap`, `update_member_label`) extends that persistent entry's TTL (`extend_member_ttl`).

**Limitation:** Soroban persistent entries still require periodic on-chain interaction (or external ledger TTL bump transactions) if a vault or member sits completely idle longer than `TTL_EXTEND_TO` ledgers.

---

## 7. Events (`contracts/kinvault/src/events.rs`)

All mutating entrypoints emit typed `#[contractevent]` records:
`VaultInitialized`, `VaultFunded`, `MemberConfigured`, `MemberRemoved` (includes `released_bonus`), `VaultFreezeChanged`, `MemberPauseChanged`, `BonusReleased`, `AllowanceWithdrawn`, `AdminWithdrawn`, `AdminTransferred` (includes `old_admin` and `new_admin`), `CapUpdated`, `MemberLabelUpdated`.

---

## 8. Frontend Interaction Path (`web/`)

1. **Wallet connection (`web/src/lib/wallet.ts`):** Connects Freighter (`requestAccess`/`getAddress` with legacy `getPublicKey` fallback) and lifts `WalletSession` into `web/src/app/page.tsx`.
2. **State sync (`fetchVaultStateRpc` in `web/src/lib/soroban.ts`):** Simulates `get_summary()`, `list_members()`, and `get_member(addr)` against Soroban RPC and decodes `ScVal` via `scValToNative`.
3. **Transaction submission (`submitContractCall` in `web/src/lib/soroban.ts`):** Builds `Contract.call(...)`, simulates & prepares via `server.prepareTransaction(tx)`, requests signature from Freighter, broadcasts via `server.sendTransaction`, polls `server.getTransaction(hash)` until `SUCCESS`/`FAILED`, decodes `VaultError` codes (`#1`–`#12`) on failure, and re-syncs on-chain state on `CONFIRMED`.
