# KinVault Architecture

## On-Chain Contract (`contracts/kinvault`)
- **Instance Storage:** `VaultConfig` (admin, SEP-41 token address, frozen flag, totals) and `MemberList`.
- **Persistent Storage:** Per-member `MemberAllowance` records keyed by `DataKey::Member(Address)` with automatic TTL renewal on every mutation.
- **Safety Invariants:**
  - Every admin mutation requires `cfg.admin.require_auth()`.
  - Every withdrawal requires `member.require_auth()`, checks global `frozen` and per-member `paused`, resets rolling periods deterministically via `env.ledger().timestamp()`, and consumes period cap before one-off bonus balances.

## Consumer Web App (`web/`)
- Next.js / React TypeScript frontend with Freighter wallet adapter (`src/lib/wallet.ts`), pure rolling-allowance calculator (`src/lib/kinvault.ts`), and interactive withdrawal preview cards (`src/components/MemberWithdrawCard.tsx`).
