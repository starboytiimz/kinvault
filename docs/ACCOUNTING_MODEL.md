# KinVault accounting model

KinVault holds one token that follows Stellar's SEP-41 token interface. The contract counts whole units at the token's smallest denomination. For native Stellar XLM (7 decimals), 10,000,000 stroops equal 1 XLM.

| Variable | Meaning |
| --- | --- |
| `current_balance` (B) | Live token contract balance of the vault address. |
| `total_deposited` (F) | Lifetime sum of successful `fund` transfers into the vault. |
| `total_withdrawn` (W) | Lifetime sum of successful member payouts, including their bonus portions. |
| `total_bonus_withdrawn` (P) | Lifetime sum of bonus portions paid to members. Regular member payouts total W − P. |
| `total_admin_withdrawn` (A) | Lifetime sum of successful administrative payouts. |
| `bonus_balance` (bᵢ) | A member's outstanding bonus. |
| `total_reserved_bonuses` (R) | Sum of outstanding bonuses across active members. |
| `cap_per_period` (Cᵢ) | A member's permission to draw from the unreserved shared pool during one period. |
| `withdrawn_in_period` (Dᵢ) | Regular amount spent in the recorded period. The effective amount is zero once the period elapses. |
| Remaining period allowance (Lᵢ) | `max(0, Cᵢ - Dᵢ)` using effective period spending. |
| `available_for_admin_withdraw` (U) | Live unreserved liquidity, B − R. |

## Solvency and reconciliation

- `0 ≤ R = sum(bᵢ) ≤ B` and `0 ≤ P ≤ W`.
- With only transfers through KinVault, `B = F - W - A`. Direct transfers increase B without increasing F. Token issuer actions can also change liquidity outside KinVault's control.
- Caps may sum to more than B. For example, two 300 XLM caps are valid in a 500 XLM vault. Each withdrawal is checked against the liquidity available when it executes.
- Cumulative totals survive member removal and re-addition. The active registry contains each active persistent member record once.

## Posting a transaction

Funding transfers a positive amount into the vault and adds it to lifetime funding (F). Releasing a bonus requires a positive amount no greater than the unreserved balance (U). The release adds to the member's bonus and the vault's reservation total without moving tokens.

A withdrawal requires the member's authorization, an unfrozen vault, an unpaused member and a positive amount. The regular portion uses the smaller of the request, the remaining period allowance and the unreserved balance. The member's own bonus covers any remainder. The available payout is `min(Lᵢ, U) + bᵢ`, bounded by the vault balance.

A successful payout increases period spending (Dᵢ) by its regular portion and lifetime member payouts (W) by its full amount. It reduces the member bonus and vault reservation by the bonus portion. The same portion increases lifetime bonus payouts (P).

Removal deletes the member record and removes their address from the registry. It subtracts only their unpaid bonus from reservations. Historical totals and the token balance stay the same.

An administrator withdrawal requires authorization and a positive amount no greater than the unreserved balance. The transfer goes to the administrator and increases lifetime administrator payouts (A). Emergency recovery follows the same rule while frozen.

Freeze and pause affect member payouts. Funding and administrator configuration can continue. Period expiry uses elapsed ledger seconds. A successful post-expiry withdrawal starts a new period. A cap change preserves recorded spending.

For existing callers, `remaining_allowance` and the return value of `withdraw` report the nominal combined permission (period remainder plus bonus). They do not include liquidity, pause or freeze checks. An unrepresentable combined result returns a typed overflow error. `next_reset_timestamp` also returns a typed error if the absolute deadline is outside the timestamp range.

A failed operation rolls back token movement, contract state, TTL changes and committed contract events. Token assumptions, authorization, storage lifecycle and deployment compatibility are described in the [architecture](ARCHITECTURE.md).
