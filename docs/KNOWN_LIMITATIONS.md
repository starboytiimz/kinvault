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
- **Shared-pool over-allocation (Option A):** Rolling period caps are withdrawal permissions on a shared pool, not locked per-member escrow. If multiple members' caps exceed `vault_balance`, withdrawals are first-come-first-served until the vault is refilled, and insufficient liquidity returns `VaultError::InsufficientVaultBalance`.
- **Direct out-of-band transfers:** Tokens sent directly to the contract address via `token.transfer` (bypassing `fund()`) increase `vault_balance` and `available_for_admin_withdraw` without incrementing `total_deposited`.

## 4. Token Compatibility Limitations
- Tested against Soroban's built-in Stellar Asset Contract (`register_stellar_asset_contract_v2`), which models standard Stellar SACs like USDC.
- **Not tested or supported:** Fee-on-transfer tokens, rebasing tokens, or custom tokens with non-standard `transfer`/`balance` semantics.

## 5. Storage & Scaling Limitations
- **Soroban TTL expiration:** Active mutations extend instance and member persistent TTLs (`TTL_THRESHOLD = 50_000`, `TTL_EXTEND_TO = 200_000` ledgers). Vaults or member entries left completely idle longer than 200,000 ledgers (~11.5 days) can be archived by the network and require state restoration.
- **Member list size:** `DataKey::MemberList` is stored as a `Vec<Address>` in instance storage. This is well-suited for household sizes (2–20 members) but is not designed for thousands of recipients.

## 6. Testnet Proof Token Note
- The reproducible live Testnet flagship proof in `docs/EVIDENCE.md` uses the official Stellar Testnet Native XLM Stellar Asset Contract (`CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`, 7-decimal SEP-41 SAC) because Friendbot funds Testnet accounts with XLM automatically. The contract is token-agnostic across standard SEP-41 SACs (including Testnet/Mainnet USDC SAC).
