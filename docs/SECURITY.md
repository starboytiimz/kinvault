# KinVault Security Model

## 1. Threat Model

KinVault protects a shared household SEP-41 token pool against:

1. **Member overspending:** A member attempting to withdraw above their configured rolling period cap + approved bonus.
2. **Cross-member theft:** One household member attempting to withdraw another member's allowance.
3. **Unauthorized configuration changes:** Any non-admin attempting to add/remove members, alter caps, release bonuses, pause/freeze, sweep funds, or hijack admin ownership.
4. **Bonus rug / double-counting:** An admin sweeping funds already committed as approved member bonuses, or a member withdrawing the same bonus twice.
5. **State desynchronization:** Stale member list entries after removal, arithmetic overflow, or partial state updates on failed token transfers.

---

## 2. Financial invariants

Local tests against the Stellar Asset Contract cover bonus solvency, reservation consistency, transfer failure atomicity, authorization failures, membership consistency and token conservation. Regular member payouts and administrative payouts use unreserved liquidity. A member bonus payout uses only the recipient's reservation and reduces it by exactly the amount paid. Historical member payouts include bonuses, and bonus payouts have a separate lifetime subtotal. See the [accounting model](ACCOUNTING_MODEL.md) for the equations and the [verification guide](EVIDENCE.md) for test results.

## 3. Privileged Operations & Admin Trust Assumptions

The household `admin` is a **trusted custodial manager** with the following powers:
- Add, update, pause, or remove any member (`set_member`, `update_cap`, `set_member_paused`, `remove_member`).
- Release backed bonuses (`release_bonus`) and freeze or unfreeze member withdrawals (`set_frozen`).
- Reclaim unreserved funds via `admin_withdraw`, including while `frozen == true` (explicit emergency-recovery policy).
- Propose or cancel an administrator handover (`propose_admin`, `cancel_admin_transfer`); the proposed recipient must explicitly call `accept_admin` before ownership transfers.

**Important trust caveat:** Because `remove_member` releases a removed member's unspent `bonus_balance` back to unreserved funds, a malicious admin could remove a member and then call `admin_withdraw`. KinVault is designed for household trust hierarchies (parent/guardian/household manager), not adversarial trustless escrow against a malicious admin.

---

## 4. Known Security Limitations

1. **Initialization and ownership:** Fresh deployments bind `admin` and `token` atomically in `__constructor` during contract creation, preventing front-run initialization. Administrator handovers use a two-step `propose_admin` -> `accept_admin` flow (with `cancel_admin_transfer`), so the current admin keeps control until the intended recipient signs. Always verify the deployed contract's `admin` and `token` before funding. (The earlier Testnet demonstration instance `CBOZGUZN...` runs the prior `78238680...` artifact and is already initialized.)
2. **Liquidity and issuer controls.** Regular payouts can fail when unreserved liquidity is exhausted. An external token issuer action can leave the vault insolvent or block transfers. Balance-dependent operations reject a negative unreserved balance. New funding or removal of an outstanding bonus can restore solvency.
3. **SEP-41 token assumptions:** KinVault assumes standard, non-fee-on-transfer, non-rebasing SEP-41 tokens (such as the native XLM SAC) where `transfer(from, to, amount)` moves exactly `amount`. Fee-on-transfer or malicious custom tokens are not supported and have not been tested.
4. **No external security audit:** This contract has not undergone an independent third-party smart-contract audit and is **not production-ready for mainnet funds**.
5. **Storage archival:** Successful mutations renew vault and active member records on schedule. An idle vault can still require restoration, and the periodic refresh has a resource cost that grows with membership. The web client now inspects instance and member TTLs via `getLedgerEntries` and displays restoration guidance when entries are low or archived.
6. **Dependency advisories (`Cargo.lock`):** OSV reports 13 RustSec advisories in `Cargo.lock`; only `heapless 0.8.0` (pulled transitively via `soroban-sdk 29.0.1` -> `stellar-strkey 0.0.16`) is in the `wasm32v1-none` target tree. Source inspection of `stellar-strkey 0.0.16` confirms it imports only `heapless::{String, Vec}` over `u8` bytes (none of the affected `FindMutView`, `Spsc`, `IndexMap`, or custom `Drop` APIs), and KinVault does not invoke `stellar-strkey` encoding at contract runtime. Upgrading `heapless` to `0.9.4` awaits an upstream `stellar-strkey` / `soroban-sdk` release. `npm audit --audit-level=high` reports zero findings.
