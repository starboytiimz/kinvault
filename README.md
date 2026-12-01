# KinVault

Programmable Family Allowance & Diaspora Household USDC Vault on Stellar Soroban.

## Overview

KinVault lets a household manager lock SEP-41 tokens (e.g., USDC) into a Soroban smart contract and configure rolling weekly/monthly withdrawal caps per family member — eliminating ad-hoc remittance friction while preserving emergency freeze and per-member pause safeguards.

### Smart Contract (`contracts/kinvault` — `soroban-sdk 29.0.1`)
- **Vault Management:** `init`, `fund`, `vault_balance`, `get_vault`, `get_summary`, `admin_withdraw`, `transfer_admin`, `set_frozen`.
- **Member Allowances:** `set_member`, `remove_member`, `update_cap`, `update_member_label`, `set_member_paused`, `release_bonus`, `list_members`, `is_member`, `member_count`, `next_reset_timestamp`, `remaining_allowance`.
- **Member Withdrawals:** `withdraw` enforces rolling period resets, consumes period allowance before bonus balance, checks freeze/pause guards, extends Soroban storage TTL, and emits modern typed `#[contractevent]` records.
- **Security Tests:** 10 Soroban host tests including 3 explicit `require_auth()` authorization-failure panic tests (`set_frozen`, `withdraw`, `transfer_admin`).

### Web Consumer App (`web/` — Next.js 15 / React 19 / TypeScript)
- Interactive multi-tab UI (`Parent Vault Manager`, `Member Withdraw Portal`, `Tx Receipts`) with live allowance progress bars, Freighter wallet connection & XDR signing (`web/src/lib/wallet.ts`), `@stellar/stellar-sdk` Soroban RPC simulation & transaction submission (`web/src/lib/soroban.ts`), and Stellar Expert Testnet links.

## Build, Test & Verify

Run the complete single-command verification script (Rust contract tests, optimized `stellar contract build` WASM compilation, and Node web tests):

```bash
./scripts/verify-all.sh
```

### Deploy to Stellar Testnet

```bash
cp web/.env.example web/.env.local
STELLAR_SOURCE=alice ./scripts/deploy-testnet.sh
# Paste the printed Contract ID into web/.env.local (NEXT_PUBLIC_KINVAULT_CONTRACT_ID)
cd web && npm install && npm run dev
```

## License

Apache-2.0 OR MIT
