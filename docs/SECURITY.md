# KinVault Security Model

## 1. Threat Model

KinVault protects a shared household SEP-41 token pool against:

1. **Member overspending:** A member attempting to withdraw above their configured rolling period cap + approved bonus.
2. **Cross-member theft:** One household member attempting to withdraw another member's allowance.
3. **Unauthorized configuration changes:** Any non-admin attempting to add/remove members, alter caps, release bonuses, pause/freeze, sweep funds, or hijack admin ownership.
4. **Bonus rug / double-counting:** An admin sweeping funds already committed as approved member bonuses, or a member withdrawing the same bonus twice.
5. **State desynchronization:** Stale member list entries after removal, arithmetic overflow, or partial state updates on failed token transfers.

---

## 2. Verified Financial Invariants

Verified by unit tests and a 200-step deterministic state-machine test in `contracts/kinvault/src/test.rs`:

1. **Allowance enforcement:** A member can never withdraw more than `period_remaining + bonus_balance` in a single or cumulative sequence of calls within a rolling window.
2. **Authorization isolation:** Every privileged operation enforces `require_auth()` for the exact authorized principal (`admin`, `from`, or `member`).
3. **Atomic failure semantics:** Failed checks (`AllowanceExceeded`, `MemberPaused`, `VaultFrozen`, `InsufficientVaultBalance`, `InsufficientUnreservedBalance`, `ArithmeticOverflow`) and failed SEP-41 transfers leave all vault and member state unchanged.
4. **Accounting reconciliation:** Absent direct out-of-band token transfers to the contract address, `vault_balance == total_deposited - total_withdrawn - total_admin_withdrawn`.
5. **Bonus reservation consistency:** `total_reserved_bonuses == sum(active_member.bonus_balance)` at every state transition, and `available_for_admin_withdraw == max(0, vault_balance - total_reserved_bonuses)`.
6. **Membership consistency:** `list_members().len() == member_count() == get_summary().member_count`, with zero duplicates and exact 1:1 parity with persistent `DataKey::Member(Address)` records.
7. **Token conservation:** Across all funded, withdrawn, and reclaimed operations, total tokens across `(vault + admin + funders + members)` is strictly conserved.

---

## 3. Privileged Operations & Admin Trust Assumptions

The household `admin` is a **trusted custodial manager** with the following powers:
- Add, update, pause, or remove any member (`set_member`, `update_cap`, `set_member_paused`, `remove_member`).
- Freeze or unfreeze all member withdrawals (`set_frozen`).
- Reclaim unreserved funds via `admin_withdraw`, including while `frozen == true` (explicit emergency-recovery policy).
- Transfer administration to a new address (`transfer_admin`).

**Important trust caveat:** Because `remove_member` releases a removed member's unspent `bonus_balance` back to unreserved funds, a malicious admin could remove a member and then call `admin_withdraw`. KinVault is designed for household trust hierarchies (parent/guardian/household manager), not adversarial trustless escrow against a malicious admin.

---

## 4. Known Security Limitations

1. **Single-step `transfer_admin`:** `transfer_admin(new_admin)` takes effect immediately without requiring `new_admin` to accept. An incorrect address permanently locks admin controls. (Tracked as a contributor task in `CONTRIBUTING.md`.)
2. **Shared-pool over-allocation & bonus interplay:** Under Option A, rolling period caps are unreserved permissions. If the vault has $100 and Member A has a $60 bonus while Member B has a $50 cap, Member B withdrawing $50 reduces vault balance to $50 (below Member A's $60 bonus). `admin_withdraw` remains blocked (`available_for_admin_withdraw == 0`), and Member A can withdraw up to available liquidity ($50) until the vault is topped up.
3. **SEP-41 token assumptions:** KinVault assumes standard, non-fee-on-transfer, non-rebasing SEP-41 tokens (such as Stellar USDC SAC) where `transfer(from, to, amount)` moves exactly `amount`. Fee-on-transfer or malicious custom tokens are not supported and have not been tested.
4. **No external security audit:** This contract has not undergone an independent third-party smart-contract audit and is **not production-ready for mainnet funds**.
5. **Storage expiration:** Idle vaults or members untouched for more than `TTL_EXTEND_TO` (200,000 ledgers) may be archived by Soroban state expiration and require restoration.
