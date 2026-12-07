# KinVault — Known Limitations

KinVault is currently a **Testnet-stage reference implementation** and is **not audited or ready for mainnet funds**.

## 1. Unsupported Functionality
- **No multi-asset vaults:** Each deployed KinVault contract manages exactly one SEP-41 token (configured at `init`).
- **No multi-sig / co-admin governance:** Administration is controlled by a single `admin: Address`. (Using a Stellar multi-sig account or smart-wallet contract as `admin` is possible externally, but not natively managed by KinVault.) Admin handovers require two steps (`propose_admin` then `accept_admin`).
- **No automatic push payouts:** Members must initiate (`withdraw`) their own withdrawals; there is no scheduled push-transfer keeper.
- **No spending-category enforcement on-chain:** `label` (e.g., `"Tuition"`, `"Groceries"`) is descriptive metadata only; the contract cannot verify how withdrawn tokens are spent off-chain.
- **No fiat on/off-ramp integration:** KinVault interacts strictly with SEP-41 tokens on Stellar; acquiring or cashing out tokens requires external Stellar anchors/wallets.

## 2. Trust Assumptions & Admin Privileges
- **Trusted household administrator:** The `admin` can freeze the vault, pause or remove any member, lower caps, and reclaim unreserved funds via `admin_withdraw` (including while frozen).
- **Bonus release on member removal:** Removing a member releases their unspent `bonus_balance` back to unreserved funds. KinVault is not designed to protect members against an adversarial admin.

## 3. Accounting & Solvency Caveats
- **Shared-pool over-allocation (Option A):** Rolling period caps are withdrawal permissions on a shared pool, not locked per-member escrow. Regular withdrawals share unreserved liquidity. A member can also withdraw their own backed bonus. A payout can fail due to insufficient live balance or insufficient unreserved funds.
- **Direct out-of-band transfers:** Tokens sent directly to the contract address via `token.transfer` (bypassing `fund()`) increase `vault_balance` and `available_for_admin_withdraw` without incrementing `total_deposited`.

## 4. Token Compatibility Limitations
- Tested against Soroban's built-in Stellar Asset Contract (`register_stellar_asset_contract_v2`) and live native Testnet XLM SAC.
- **Not tested or supported:** Fee-on-transfer tokens, rebasing tokens, or custom tokens with non-standard `transfer`/`balance` semantics.

## 5. Storage & Scaling Limitations
- **Soroban TTL expiration:** Successful mutations maintain vault and member TTLs, including a periodic refresh of every active member. If the vault is idle until its TTL runs out, the network can archive its state and require restoration.
- **Member list size:** `DataKey::MemberList` is stored as a `Vec<Address>` in instance storage. This is well-suited for household sizes (2–20 members) but is not designed for thousands of recipients.

## 6. Testnet Proof Token Note
- Live Testnet proofs use the seven-decimal native XLM SAC (`CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`). Live stablecoin (e.g. USDC or NGN) behavior remains unverified. [Evidence guide](EVIDENCE.md)
- Browser reads used live Testnet RPC with an extension-message fixture; the hardened Testnet flagship (`CBBB5FG36P2MRJCW7PP65GW74NXOHAAIMXXGGHUSQZVICHJRRJ6C4NOM`) settled via Stellar CLI identities. Real browser Freighter signing of a live Testnet write remains unverified.
- RPC transaction history is finite. Pending receipts now persist in browser `localStorage` and reconcile on reload without auto-retrying; if RPC retention has moved past the preparation ledger, the receipt stays `PENDING` with archive/explorer guidance.

## Supported workflow and validation gaps

- Both local release-WASM tests and the live Testnet deployment (`CBBB5FG36P2MRJCW7PP65GW74NXOHAAIMXXGGHUSQZVICHJRRJ6C4NOM`, WASM `87be49d8...`) confirm two independent member withdrawals, backed bonus reservation, frozen unreserved recovery, and Member 2's settled 25 XLM bonus payout reconciling to 0. Real browser Freighter signing remains unverified.
- KinVault has no verified domestic NGN asset or bank round trip, verified production payment rail, or independent household study. Native Testnet XLM evidence does not validate stablecoin cash-out, NGN bill payments, or household adoption. The Lagos study remains on hold.
- Essential bills require separate funding. A cap is permission to draw against shared liquidity. Member removal releases any unpaid bonus.
- Fresh deployments use an atomic `__constructor` and two-step admin handover (`propose_admin` -> `accept_admin`). Arbitrary token contracts and issuer restrictions need asset-specific review. KinVault has not undergone an independent security audit and makes no production-readiness claim.
- Pending receipts persist across browser reloads in `localStorage` and block duplicate resends while `PENDING`; clearing browser storage still loses local history, so retain transaction hashes before retrying any uncertain payment.
