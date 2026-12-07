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
  - `token: Address` — SEP-41 token contract ID (e.g., native XLM SAC).
  - `frozen: bool` — Global emergency halt flag for member withdrawals.
  - `total_deposited: i128` — Cumulative token units deposited via `fund()`.
  - `total_withdrawn: i128` — Cumulative member payouts, including bonus portions.
  - `total_bonus_withdrawn: i128` — Cumulative bonus portions paid to members.
  - `total_admin_withdrawn: i128` — Cumulative unreserved token units reclaimed via `admin_withdraw()`.
  - `total_reserved_bonuses: i128` — Sum of `bonus_balance` across all currently active members.
- `DataKey::MemberList` -> `Vec<Address>`:
  - Active member address registry kept synchronized with persistent `DataKey::Member(Address)` entries on `set_member` and `remove_member`.
- `DataKey::LastMemberTtlRefresh` stores the ledger sequence of the last full member TTL refresh.
- `DataKey::PendingAdmin` -> `Address` (optional): pending administrator address during a two-step handover.

### Persistent Storage
- `DataKey::Member(Address)` -> `MemberAllowance`:
  - `member: Address`
  - `label: String`
  - `cap_per_period: i128` — Rolling spending cap in smallest token units (e.g., 7-decimal stroops for native XLM).
  - `period_seconds: u64` — Rolling window length (`>= 3600` seconds).
  - `period_start: u64` — Ledger Unix timestamp when the current rolling window began.
  - `withdrawn_in_period: i128` — Amount withdrawn from the current rolling window.
  - `bonus_balance: i128` — Approved one-off bonus credits backed by vault balance.
  - `paused: bool` — Per-member withdrawal pause flag.

---

## 3. Financial model

Allowances draw from the unreserved shared pool. A member can also draw from their own backed bonus. Both regular member payouts and administrative payouts preserve the funds backing other obligations. The administrator can recover unreserved funds while frozen. See the [accounting model](ACCOUNTING_MODEL.md) for fields, equations and failure rules.

## 4. Rolling periods

A period expires once elapsed ledger seconds reach the configured length. The next successful withdrawal starts a new period. Reads use zero effective spending once the period has elapsed. Lowering the cap below recorded spending leaves the regular remainder at zero until reset or a later cap increase. Bonus spending does not use the period cap. `next_reset_timestamp` uses checked addition to report the deadline.

## 5. Authorization Matrix

| Entrypoint | Classification | Required authorization and token calls |
| --- | --- | --- |
| `__constructor` | Atomic deployment initialization | Runs atomically during contract creation (`CreateContractV2`), binding `admin` and `token` with no uninitialized window. |
| `fund` | Funder-authorized token interaction | The funder signs the vault call and resulting SEP-41 transfer. |
| `set_member`, `remove_member`, `set_frozen`, `set_member_paused`, `update_cap`, `update_member_label` | Administrator action | The current administrator signs. |
| `release_bonus` | Administrator action and token balance read | The current administrator signs. |
| `admin_withdraw` | Administrator-authorized token interaction | The current administrator signs. The vault transfers its tokens to that administrator. |
| `propose_admin`, `cancel_admin_transfer` | Privileged handover management | The current administrator signs. Existing admin retains sole control until acceptance. |
| `accept_admin` | Recipient-authorized handover completion | The proposed `PendingAdmin` signs and becomes the sole administrator. |
| `withdraw` | Member-authorized token interaction | The named member signs. The vault transfers its tokens to that member. |
| `get_vault`, `get_pending_admin`, `get_member`, `remaining_allowance`, `list_members`, `next_reset_timestamp`, `is_member`, `member_count` | Public read | No authorization required. |
| `vault_balance`, `available_for_admin_withdraw`, `get_summary` | Public read with SEP-41 balance call | No authorization required. |

The vault cannot be its own token, administrator, funder or registered member.

## 6. Storage TTL lifecycle

Initialization and all successful mutations extend instance and code TTL when they approach the renewal threshold. Member writes extend the affected persistent key. Successful mutations also renew all active member keys on a ledger-based schedule, so an active vault keeps idle member records and their bonus liabilities live. Removal prunes a key before the renewal can reach it.

The extension target is 200,000 ledgers, capped by the network maximum. The threshold is the smaller of 50,000 ledgers and half the effective target. Public reads leave TTL unchanged. Periodic full renewal costs increase with the number of members. Idle vaults can still archive and require ledger restoration before use. This contract does not manage the storage TTL of the separate token contract. [Soroban SDK 29.0.1 storage source](https://github.com/stellar/rs-soroban-sdk/blob/v29.0.1/soroban-sdk/src/storage.rs), [Stellar state archival](https://developers.stellar.org/docs/learn/fundamentals/contract-development/storage/state-archival).

## 7. Events

Every successful mutation emits a typed contract event. `AllowanceWithdrawn.amount` is the full member payout. A payout with a bonus portion also emits `BonusWithdrawn.amount` for that portion. Indexers can subtract the latter from the former to obtain the regular portion. `MemberRemoved.released_bonus` records the unpaid obligation canceled at removal. `MemberConfigured` includes the cap and period. `AdminTransferred` records both administrator addresses, and `MemberLabelUpdated` identifies the member and administrator without duplicating the label.

## 8. Frontend Interaction Path (`web/`)

1. **Wallet connection.** The Freighter extension SDK requests access. KinVault checks the wallet network on connect and before signing. It checks the selected account and returned signer before submitting.
2. **State sync.** Soroban RPC simulations read the summary, active member list, member records, remaining allowances, and the token's decimals and symbol. The dashboard requires the reads to agree on a ledger and checks the reservation totals. A contract ID change invalidates the previous snapshot.
3. **Transaction submission.** The application builds and prepares typed XDR with the Stellar SDK. It checks that the wallet signed the prepared envelope, submits it through RPC, and polls for a ledger result. It refreshes balances only after confirmation. A receipt with unknown status keeps its transaction hash for a manual status check.
4. **Older deployments.** A compatible summary includes the cumulative bonus payout field. A readable summary without that field stays read-only. Replacing a deployment is a separate operation.

## 9. Token errors and deployment compatibility

Recoverable token transfer failures return `TokenTransferFailed` (#14) from `fund`, `withdraw` and `admin_withdraw`. This keeps the configured token's error codes from being interpreted as KinVault accounting errors. Soroban diagnostic events can still provide the inner token error.

Stage 1 adds a required field to the persisted `VaultConfig` and returned `VaultSummary`, adds an instance key, and changes member configuration, label update and freeze events. It adds `ArithmeticUnderflow` (#13). The previous config cannot be decoded as the new layout. KinVault has no in-place upgrade or migration entrypoint. Existing instances keep their existing behavior. Use a fresh deployment to run Stage 1. Historical bonus payouts would need to be reconstructed from reliable evidence before any future migration could preserve the new cumulative counter.

## 10. Deployment and wallet trust boundaries

Initialize a controlled deployment, then verify its administrator and exact token contract before funding. The current artifact uses a public one-time initializer that authorizes the proposed administrator. It has no constructor binding that address at deployment. A public uninitialized instance is unsuitable for a funded rollout. The contract and its token are separate, and the token's issuer rules can affect transfers. The verified live scope is the native XLM asset contract on Testnet.

The browser observes contract state and confirmation through the configured RPC. On sync failure it discards the snapshot and disables writes. An indeterminate receipt requires an archive or explorer check before retry when RPC history has rolled past the prepared transaction. Session receipts are not a durable transaction history. Never enter private keys in the app. See [known limitations](KNOWN_LIMITATIONS.md).
