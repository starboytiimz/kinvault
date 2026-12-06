# KinVault — Reviewer Verification & Evidence Guide

Run `./scripts/verify-all.sh` from the repository root to verify the current code. The verifier builds the optimized contract, runs 39 contract tests and 12 web tests, and checks formatting, Clippy, TypeScript and the production web build.

The latest local contract build was 21,103 bytes with SHA-256 `7823868091edd22a45e0370dd7d04ebfc7d0310bd532be8cb972a32ef1a665ae`. The web dependency audit reported four findings, three high and one moderate. npm proposed major upgrades to Next.js and the Stellar SDK. [PostCSS advisory](https://github.com/advisories/GHSA-qx2v-qp2m-jg93) · [TOML advisory](https://github.com/advisories/GHSA-82x6-q7mm-w9cf)

The hosted CI and live Testnet records below apply to the revision and artifact identified in each section.

---

## 1. Environment & Toolchain Verified

- **Verified Green CI Commit SHA:** `3ac77c43caa7b1643f41520ce719fe2bdd0f1c05` (`main`)
- **Hosted GitHub Actions CI Run (PASS):** https://github.com/starboytiimz/kinvault/actions/runs/46705842854 (`soroban-contract` passed in 2m2s; `web` passed in 30s)
- `rustc 1.95.0 (59807616e 2026-04-14)`
- `cargo 1.95.0 (f2d3ce0bd 2026-03-21)`
- Rust targets: `wasm32v1-none`, `wasm32-unknown-unknown`, `x86_64-unknown-linux-gnu`
- `stellar 28.1.0` (`stellar-xdr 28.0.0`)
- `soroban-sdk 29.0.1`
- `node v22.23.5`, `npm 10.9.9`

---

## 2. Independent Local Reproduction

Run the current verification entrypoint from the repository root. It installs web dependencies from the lockfile and includes the release-WASM tests.

```bash
./scripts/verify-all.sh
```

---

## 3. Historical local results (`./scripts/verify-all.sh`)

| Check | Command | Status | Observed Output |
|---|---|---|---|
| Contract tests | `cargo test` | **PASS** | 26 passed, 0 failed (`test::*` including 13 negative/cross-actor auth tests, TTL lifecycle test, C1 membership regression, Option A solvency test, 200-step state-machine invariant test) |
| Rust lints | `cargo clippy --all-targets -- -D warnings` | **PASS** | 0 warnings, 0 errors |
| WASM release build | `./scripts/build-wasm.sh` (`stellar contract build`) | **PASS** | `target/wasm32v1-none/release/kinvault.wasm`, `19908` bytes optimized (22 exported functions) |
| WASM SHA-256 | `sha256sum target/wasm32v1-none/release/kinvault.wasm` | **VERIFIED** | `a9a4f214bbe2a5f966cc597e73b807576a670080643953aa80ec79b2ddafff89` |
| Web unit tests | `node --test web/src/lib/*.test.mjs` | **PASS** | 7 passed, 0 failed |
| Web TypeScript check | `npm --prefix web run typecheck` | **PASS** | `tsc --noEmit` exited 0 |
| Web production build | `npm --prefix web run build` | **PASS** | Next.js 15.5.29 compiled and prerendered `/` (`8.32 kB`) cleanly |

---

## 4. Live Stellar Testnet Flagship Proof (Independently Inspectable)

Executed via `./scripts/demo-testnet.sh` on Stellar Testnet (`Test SDF Network ; September 2015`):

- **Deployed Contract ID:** `CAN2FSI5OXGDQQ3HZUW2FBQKQR5QX5UAFQLL5WCG5X5KCHRFPRJF6WHY`
  - Inspect contract: https://lab.stellar.org/r/testnet/contract/CAN2FSI5OXGDQQ3HZUW2FBQKQR5QX5UAFQLL5WCG5X5KCHRFPRJF6WHY
- **SEP-41 Token Contract (Testnet Native XLM SAC):** `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
- **Deployed WASM SHA-256:** `a9a4f214bbe2a5f966cc597e73b807576a670080643953aa80ec79b2ddafff89`
- **Admin Address:** `GBKF7JER7NYQRNR67XPM262BIGS2TGE7N6LQ4SJCML3V6FPYQ7CWHLYW`
- **Member 1 Address (`Tuition`, 60 / 3600s):** `GDFA4CJM6MZ4AO6XTDLBIJSZFMTJDK7XANY3MCGP6KODXUDUN3KBHPSU`
- **Member 2 Address (`Groceries`, 100 / 3600s):** `GAK3MK3KF6GDKF5HA5JX5RFTBQVKJBXN6ZYGGIO7AZUPSAHM5ZP54UW6`

### On-Chain Transaction Trail

| Step | Action | Result | Transaction Hash / Explorer Link |
|---|---|---|---|
| 1 | Upload WASM | Confirmed | [`286af455...edff45`](https://stellar.expert/explorer/testnet/tx/286af455477410e6bfd72de8c8ae9b6809b35a4c75e35b0ed6beb01a4bedff45) |
| 2 | Deploy Contract | Confirmed | [`d85f3772...1402d4`](https://stellar.expert/explorer/testnet/tx/d85f37724af0ab93729f6ec5e788863a5029e078a2ddbbca9b1a68f13c1402d4) |
| 3 | `init(admin, token)` | Confirmed (`VaultInitialized`) | [`a4249af3...f040bf`](https://stellar.expert/explorer/testnet/tx/a4249af3db22b71ee37126c71c0fe8def7992b9bf91f4db37ef1c347e8f040bf) |
| 4 | `fund(admin, 200.0000000)` | Confirmed (`VaultFunded`, balance `2000000000`) | [`9b183948...1661e0`](https://stellar.expert/explorer/testnet/tx/9b183948f6024b197f5617bdae71c918303a97a3c10e1fb606f945ad5b1661e0) |
| 5 | `set_member` (Member 1: 60 / 3600s) | Confirmed (`MemberConfigured`) | [`1af2ff19...7d6200`](https://stellar.expert/explorer/testnet/tx/1af2ff19599151bceeffbe48585d4f050877b265d93a28bbe0568c637c7d6200) |
| 6 | `set_member` (Member 2: 100 / 3600s) | Confirmed (`MemberConfigured`) | [`1d58cc61...0041af`](https://stellar.expert/explorer/testnet/tx/1d58cc61a9e498079ffd7b3555198d546ac47e687ca67418e1846eefe70041af) |
| 7 | Member 1 `withdraw(40.0000000)` | Confirmed (`AllowanceWithdrawn`, rem `200000000`) | [`6394fd23...7ea9b7`](https://stellar.expert/explorer/testnet/tx/6394fd23d6ae6c3a4aae98b9d544fb49058ca1c556de05a79f07464f1c7ea9b7) |
| 8 | Member 1 `withdraw(30.0000000)` | **Rejected on-chain** (`HostError: Error(Contract, #8)` — `AllowanceExceeded`) | Simulation rejected (no state change) |
| 9 | Admin `set_member_paused(member1, true)` | Confirmed (`MemberPauseChanged`) | [`731ed8a3...b7b4d4`](https://stellar.expert/explorer/testnet/tx/731ed8a30ec764a5253c754b7d4066137256b3394e6ccb05781473be15b7b4d4) |
| 10 | Paused Member 1 `withdraw(5.0000000)` | **Rejected on-chain** (`HostError: Error(Contract, #7)` — `MemberPaused`) | Simulation rejected (no state change) |
| 11 | Admin `set_member_paused(member1, false)` | Confirmed (`MemberPauseChanged`) | [`e8d844c3...b53000`](https://stellar.expert/explorer/testnet/tx/e8d844c35e97e7a5109bf72bc8539896c6ccfcf3e940acab27a02c17dbb53000) |
| 12 | Member 1 `withdraw(20.0000000)` | Confirmed (`AllowanceWithdrawn`, rem `0`) | [`5ba2b6b8...b31f90`](https://stellar.expert/explorer/testnet/tx/5ba2b6b85e19f9a6eee62c27c8598ed01eb0742ed14f2f965ebb476149b31f90) |

### Independent Query Verification

Any reviewer with `stellar` CLI can query the live Testnet contract directly:

```bash
stellar contract invoke --id CAN2FSI5OXGDQQ3HZUW2FBQKQR5QX5UAFQLL5WCG5X5KCHRFPRJF6WHY --source <ANY_TESTNET_KEY> --network testnet -- get_summary
stellar contract invoke --id CAN2FSI5OXGDQQ3HZUW2FBQKQR5QX5UAFQLL5WCG5X5KCHRFPRJF6WHY --source <ANY_TESTNET_KEY> --network testnet -- list_members
stellar contract invoke --id CAN2FSI5OXGDQQ3HZUW2FBQKQR5QX5UAFQLL5WCG5X5KCHRFPRJF6WHY --source <ANY_TESTNET_KEY> --network testnet -- get_member --member GDFA4CJM6MZ4AO6XTDLBIJSZFMTJDK7XANY3MCGP6KODXUDUN3KBHPSU
```

Observed `get_summary()` result after Step 12:
```json
{
  "admin": "GBKF7JER7NYQRNR67XPM262BIGS2TGE7N6LQ4SJCML3V6FPYQ7CWHLYW",
  "available_for_admin_withdraw": "1400000000",
  "current_balance": "1400000000",
  "frozen": false,
  "member_count": 2,
  "token": "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC",
  "total_admin_withdrawn": "0",
  "total_deposited": "2000000000",
  "total_reserved_bonuses": "0",
  "total_withdrawn": "600000000"
}
```
