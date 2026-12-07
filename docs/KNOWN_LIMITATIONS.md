# KinVault — Known Limitations

KinVault is currently a **Testnet-stage reference implementation** and is **not audited or ready for mainnet funds**.

## 1. Unsupported Functionality
- **No multi-asset vaults:** Each deployed KinVault contract manages exactly one SEP-41 token (configured at `init`).
- **No multi-sig / co-admin governance:** Administration is controlled by a single `admin: Address`. (Using a Stellar multi-sig account or smart-wallet contract as `admin` is possible externally, but not natively managed by KinVault.)
- **No two-step admin transfer:** `transfer_admin(new_admin)` transfers control immediately without an acceptance step.
- **No automatic push payouts:** Members must initiate (`withdraw`) their own withdrawals; there is no scheduled push-transfer keeper.
- **No spending-category enforcement on-chain:** `label` (e.g., `"Tuition"`, `"Groceries"`) is descriptive metadata only; the contract cannot verify how withdrawn USDC is spent off-chain.
- **No fiat on/off-ramp integration:** KinVault interacts strictly with SEP-41 tokens on Stellar; acquiring or cashing out USDC requires external Stellar anchors/wallets.

## 2. Trust Assumptions & Admin Privileges
- **Trusted household administrator:** The `admin` can freeze the vault, pause or remove any member, lower caps, and reclaim unreserved funds via `admin_withdraw` (including while frozen).
- **Bonus release on member removal:** Removing a member releases their unspent `bonus_balance` back to unreserved funds. KinVault is not designed to protect members against an adversarial admin.

## 3. Accounting & Solvency Caveats
- **Shared-pool over-allocation (Option A):** Rolling period caps are withdrawal permissions on a shared pool, not locked per-member escrow. Regular withdrawals share unreserved liquidity. A member can also withdraw their own backed bonus. A payout can fail due to insufficient live balance or insufficient unreserved funds.
- **Direct out-of-band transfers:** Tokens sent directly to the contract address via `token.transfer` (bypassing `fund()`) increase `vault_balance` and `available_for_admin_withdraw` without incrementing `total_deposited`.

## 4. Token Compatibility Limitations
- Tested against Soroban's built-in Stellar Asset Contract (`register_stellar_asset_contract_v2`), which models standard Stellar SACs like USDC.
- **Not tested or supported:** Fee-on-transfer tokens, rebasing tokens, or custom tokens with non-standard `transfer`/`balance` semantics.

## 5. Storage & Scaling Limitations
- **Soroban TTL expiration:** Successful mutations maintain vault and member TTLs, including a periodic refresh of every active member. If the vault is idle until its TTL runs out, the network can archive its state and require restoration.
- **Member list size:** `DataKey::MemberList` is stored as a `Vec<Address>` in instance storage. This is well-suited for household sizes (2–20 members) but is not designed for thousands of recipients.

## 6. Testnet Proof Token Note
- The historical Testnet proof and the prepared current-artifact runbook use the seven-decimal native XLM SAC. Live USDC behavior and Testnet execution with the current release artifact remain unverified. [Evidence guide](EVIDENCE.md)
- The browser check used a public-address fixture to read the historical vault from Testnet. Real Freighter signing, submission and receipt handling in a live browser remain unverified.
- RPC transaction history is finite. If its retention window has moved past the ledger used to prepare a transaction, a missing receipt can remain inconclusive after network expiry. Retain the hash and check a source with archived transaction history before retrying.

## Supported workflow and validation gaps

- The full bonus payout and duplicate rejection have local release-WASM evidence. The Testnet payout for Member 2 remains unsigned and unsubmitted. The browser uses desktop Freighter. A browser wallet shim or a local RPC test does not establish real extension signing.
- KinVault has no verified domestic NGN asset or bank round trip, verified production payment rail, or independent household study. Native Testnet XLM evidence does not validate stablecoin cash-out, NGN bill payments, or household adoption.
- Essential bills require separate funding. A cap is permission to draw against shared liquidity. Member removal releases any unpaid bonus.
- Use a known initialized contract and verify the administrator and token before funding. Fresh public deployments require safer initialization for production use. Arbitrary token contracts and issuer restrictions need asset-specific review. KinVault has not undergone an independent security audit and makes no production-readiness claim.
- Receipts are per browser session. Save the transaction hash and check confirmation before retrying any uncertain payment. A fresh transaction can represent a second valid draw when permission and liquidity still allow it.
