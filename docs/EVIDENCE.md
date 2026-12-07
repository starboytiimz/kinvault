# KinVault — Reviewer Verification & Evidence Guide

## Local reviewer flagship

```bash
./scripts/build-wasm.sh
KINVAULT_RELEASE_WASM="$PWD/target/wasm32v1-none/release/kinvault.wasm" \
  cargo test --locked -p kinvault --test stage2 \
  release_wasm_flagship_reconciles_two_members_and_bonus_payout -- --ignored --exact --nocapture
```

The test runs optimized bytes in an isolated Soroban host against a Stellar Asset Contract. It creates two members with caps of 110 and 10 against a 100-token pool. They draw 60 and 10. Separate over-limit and liquidity rejections leave both member records, the summary and all token balances unchanged. The admin reserves 25 for the second member. A recovery of 6 fails and a recovery of 5 succeeds while the vault is frozen. After unfreezing, a payout with scoped test-host authorization pays exactly 25, reducing the reserve to zero. A duplicate attempt fails without changing state. The final token balance is `100 − 95 − 5 = 0`. The 95 in member payouts includes 25 in bonus payouts. [Test source](../contracts/kinvault/tests/stage2.rs)

A fresh read of Testnet ledger 6121770 matched the rebuilt and installed WASM hash below. An independent token balance read and contract accounting both showed 25 XLM reserved for Member 2. Thirteen historical receipts reconcile to 2.9679101 Testnet XLM in fees. The fresh payout simulation remained unsigned and the Testnet reservation remained outstanding. The completed local payout used the test host, with no signed or submitted ledger transaction. [Existing creation receipt](https://stellar.expert/explorer/testnet/tx/669a1495f25ea5b7c485ec9d662e98c36356d70d8793efe553dd69d37a1fcbed)

## Prior verification records

Run `./scripts/verify-all.sh` from the repository root. The hardened working tree (atomic `__constructor`, two-step `propose_admin` / `accept_admin` / `cancel_admin_transfer` handover, durable pending-receipt reconciliation, TTL diagnostics, and pre-sign resource-fee preview) passed 38 native contract tests, six optimized release-WASM scenarios, and 19 web tests, as well as Rust formatting, Clippy, TypeScript, and the production web build.

The hardened contract build is 22,560 bytes with SHA-256 `87be49d8fb75e9b3c089fe92703b5c560bd61630ca229f36a814e7749588968c` (25 exported functions) and is deployed live on Stellar Testnet Protocol 30 at `CBBB5FG36P2MRJCW7PP65GW74NXOHAAIMXXGGHUSQZVICHJRRJ6C4NOM` (see Section 8). The production and full npm audits reported zero high-severity findings.

The hosted CI and live Testnet records below apply to the revision and artifact identified in each section.

---

## 1. Environment & Toolchain Verified

- Hosted CI passed on public `main` at `d552788b8f11eb22ee2c9a86ebf32b4a8e89317b` (atomic constructor + two-step admin handover, 38 native + 6 release-WASM tests, 13 web tests, npm high-severity audit, and script syntax checks). [GitHub Actions run 47804877653](https://github.com/starboytiimz/kinvault/actions/runs/47804877653)
- Earlier hosted CI passed on `main` at `d1051a1c8d0afb87b3f22f167f2256904f2cf165`. [GitHub Actions run 47788869735](https://github.com/starboytiimz/kinvault/actions/runs/47788869735)
- Earlier hosted CI passed on `main` at `58a0eef600cea3f5d2c6280fff9ee263f224d830`. [GitHub Actions run 47679021187](https://github.com/starboytiimz/kinvault/actions/runs/47679021187)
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

## 4. Historical Stellar Testnet proof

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
| 8 | Member 1 `withdraw(30.0000000)` | Simulation rejected with `Error(Contract, #8)` (`AllowanceExceeded`) | No transaction submitted |
| 9 | Admin `set_member_paused(member1, true)` | Confirmed (`MemberPauseChanged`) | [`731ed8a3...b7b4d4`](https://stellar.expert/explorer/testnet/tx/731ed8a30ec764a5253c754b7d4066137256b3394e6ccb05781473be15b7b4d4) |
| 10 | Paused Member 1 `withdraw(5.0000000)` | Simulation rejected with `Error(Contract, #7)` (`MemberPaused`) | No transaction submitted |
| 11 | Admin `set_member_paused(member1, false)` | Confirmed (`MemberPauseChanged`) | [`e8d844c3...b53000`](https://stellar.expert/explorer/testnet/tx/e8d844c35e97e7a5109bf72bc8539896c6ccfcf3e940acab27a02c17dbb53000) |
| 12 | Member 1 `withdraw(20.0000000)` | Confirmed (`AllowanceWithdrawn`, rem `0`) | [`5ba2b6b8...b31f90`](https://stellar.expert/explorer/testnet/tx/5ba2b6b85e19f9a6eee62c27c8598ed01eb0742ed14f2f965ebb476149b31f90) |

### Independent Query Verification

Any reviewer with `stellar` CLI can query the live Testnet contract directly:

```bash
VAULT=CAN2FSI5OXGDQQ3HZUW2FBQKQR5QX5UAFQLL5WCG5X5KCHRFPRJF6WHY
SOURCE=GBKF7JER7NYQRNR67XPM262BIGS2TGE7N6LQ4SJCML3V6FPYQ7CWHLYW
stellar contract invoke --id "$VAULT" --source "$SOURCE" --network testnet --send=no -- get_summary
stellar contract invoke --id "$VAULT" --source "$SOURCE" --network testnet --send=no -- list_members
stellar contract invoke --id "$VAULT" --source "$SOURCE" --network testnet --send=no -- get_member --member GDFA4CJM6MZ4AO6XTDLBIJSZFMTJDK7XANY3MCGP6KODXUDUN3KBHPSU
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

A read-only check on 2026-12-06 confirmed the historical instance still reports the hash above. At ledger 6110978, the independent XLM token balance matched the summary's 140 XLM and the member list contained two active members. Historical receipts and state belong to that Wasm.

## 5. Browser and wallet evidence

The production bundle ran in Chromium against the historical Testnet vault through read-only RPC. A public-address extension-message fixture let the app load the real summary, token metadata and member list. The older-contract warning appeared and write controls were disabled. Real Freighter confirmation, signing and live submission remain unverified. The Node tests separately cover transaction construction, simulation and preparation, cancellation, submission outcomes, expiry and pruned RPC history.

## 6. Current-artifact Testnet preparation

The fresh-deployment runbook pins the 21,103-byte WASM and defines the XLM scenario, transaction receipts, and read-only state checks.

### Authorized fresh deployment stopped at preflight

The locked build at `58a0eef600cea3f5d2c6280fff9ee263f224d830` reproduced SHA-256 `7823868091edd22a45e0370dd7d04ebfc7d0310bd532be8cb972a32ef1a665ae`. Stellar RPC and Horizon both confirmed `Test SDF Network ; September 2015`. The three funded public addresses listed in the historical record matched the designated admin, Member 1, and Member 2 aliases. The planned asset was native Testnet XLM through `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`.

The unsigned upload simulation at ledger `6111176` quoted `33,270,312` resource stroops. With a `100`-stroop inclusion bid, the quote reached the entire `3.3270412 XLM` cap before contract creation. The unsigned creation simulation returned `Error(Storage, MissingValue)`. An independent code lookup at ledger `6111179` returned zero live entries for the approved hash.

The run stopped before signing. Actual deposit and fees were both `0 XLM`. No fresh contract ID, transaction hashes, inclusion ledgers, events, or before/after vault balances exist for this run. Shared-pool withdrawals, bonus reservations, admin withdrawal protection, pause and freeze, and authorization were untested on the fresh artifact. The Member 2 bonus payout and Freighter consent flow were unexecuted.

## 7. Current-artifact Stellar Testnet flagship proof

**Confirmed deployment with a partial flagship proof.** Source commit `58a0eef600cea3f5d2c6280fff9ee263f224d830`. Optimized WASM SHA-256 `7823868091edd22a45e0370dd7d04ebfc7d0310bd532be8cb972a32ef1a665ae`. Fresh vault `CBOZGUZNQNLYIVS5CFFDOBBTIZWSXJGSKUJJYRI3QQHK2MZBA23LNVKP`. Contract creation settled in ledger `6111429` at 2026-12-06 18:13:13 UTC. Independent Stellar RPC reads verified the instance and retrieved code bytes against the authorized hash at ledger `6111429` and again at `6111467`.

The network passphrase was `Test SDF Network ; September 2015`. The asset was native Testnet XLM through `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`. The designated public accounts were admin `GBKF7JER7NYQRNR67XPM262BIGS2TGE7N6LQ4SJCML3V6FPYQ7CWHLYW`, Member 1 `GDFA4CJM6MZ4AO6XTDLBIJSZFMTJDK7XANY3MCGP6KODXUDUN3KBHPSU`, and Member 2 `GAK3MK3KF6GDKF5HA5JX5RFTBQVKJBXN6ZYGGIO7AZUPSAHM5ZP54UW6`.

| Operation | Inclusion ledger | Transaction hash | Relevant event topics | Actual fee (XLM) |
| --- | ---: | --- | --- | ---: |
| Upload exact WASM | 6111419 | [`9704a74bee52ba0e6660724331d7a978537c0986586b543afb0d71ec7732ecba`](https://stellar.expert/explorer/testnet/tx/9704a74bee52ba0e6660724331d7a978537c0986586b543afb0d71ec7732ecba) | None | 2.8931437 |
| Create vault | 6111429 | [`669a1495f25ea5b7c485ec9d662e98c36356d70d8793efe553dd69d37a1fcbed`](https://stellar.expert/explorer/testnet/tx/669a1495f25ea5b7c485ec9d662e98c36356d70d8793efe553dd69d37a1fcbed) | None | 0.0026711 |
| Initialize vault | 6111432 | [`a736fd0458008ed2d611729567ce186a3a1b226deaf89f7d892f3e5fdadafcfe`](https://stellar.expert/explorer/testnet/tx/a736fd0458008ed2d611729567ce186a3a1b226deaf89f7d892f3e5fdadafcfe) | `vault_initialized` | 0.0113494 |
| Deposit 100 XLM | 6111434 | [`02596ca92c1a2b0de802dcd0223da44f7327dafd381a77abd2b7c58d5af44a89`](https://stellar.expert/explorer/testnet/tx/02596ca92c1a2b0de802dcd0223da44f7327dafd381a77abd2b7c58d5af44a89) | `transfer`, `vault_funded` | 0.0211982 |
| Configure Member 1 | 6111436 | [`bbc1fdddc8a70701e702fd863c6f99224b72f653c02c4e6b1c8e5f2edfc6575a`](https://stellar.expert/explorer/testnet/tx/bbc1fdddc8a70701e702fd863c6f99224b72f653c02c4e6b1c8e5f2edfc6575a) | `member_configured` | 0.0176508 |
| Configure Member 2 | 6111438 | [`508e8d848802b45b65965e181955ac95c6525c03253b54f7c6daca2d2e34614a`](https://stellar.expert/explorer/testnet/tx/508e8d848802b45b65965e181955ac95c6525c03253b54f7c6daca2d2e34614a) | `member_configured` | 0.0177937 |
| Member 1 withdraws 70 XLM | 6111440 | [`bdf6f7f270effe30ef7b23cca86b9545f10f5ba7f64c4ea71d356b53e7eafc2e`](https://stellar.expert/explorer/testnet/tx/bdf6f7f270effe30ef7b23cca86b9545f10f5ba7f64c4ea71d356b53e7eafc2e) | `transfer`, `allowance_withdrawn` | 0.0010297 |
| Reserve 25 XLM for Member 2 | 6111443 | [`2d11cf44036d10ea650a178a450eb2d2794bebb742e91f6f3a54976c7a7f0d88`](https://stellar.expert/explorer/testnet/tx/2d11cf44036d10ea650a178a450eb2d2794bebb742e91f6f3a54976c7a7f0d88) | `bonus_released` | 0.0006270 |
| Pause Member 2 | 6111450 | [`110d4157c70ba703beb18d98b35f1c7f89af83a0369095c42d7c5d672425fde8`](https://stellar.expert/explorer/testnet/tx/110d4157c70ba703beb18d98b35f1c7f89af83a0369095c42d7c5d672425fde8) | `member_pause_changed` | 0.0004220 |
| Unpause Member 2 | 6111454 | [`9d133c1145503b34d8b30cb4889bb96616dba71bb60b66f31d41a3629ec466e9`](https://stellar.expert/explorer/testnet/tx/9d133c1145503b34d8b30cb4889bb96616dba71bb60b66f31d41a3629ec466e9) | `member_pause_changed` | 0.0004220 |
| Freeze vault | 6111457 | [`b14ff62321f79d81ed12ee785a9f3a2cfa540c7f7bcfb77fad42a7a2f37f2bb5`](https://stellar.expert/explorer/testnet/tx/b14ff62321f79d81ed12ee785a9f3a2cfa540c7f7bcfb77fad42a7a2f37f2bb5) | `vault_freeze_changed` | 0.0003820 |
| Recover 5 XLM while frozen | 6111461 | [`9ca5506e290c705a6986a21ab79d1cf0f69729cc04cb23f32f0a04ad9a083fb7`](https://stellar.expert/explorer/testnet/tx/9ca5506e290c705a6986a21ab79d1cf0f69729cc04cb23f32f0a04ad9a083fb7) | `transfer`, `admin_withdrawn` | 0.0008385 |
| Unfreeze vault | 6111464 | [`35c1be4c8a530a271e23c864185990a02e47d46554859c006468fec0907db71a`](https://stellar.expert/explorer/testnet/tx/35c1be4c8a530a271e23c864185990a02e47d46554859c006468fec0907db71a) | `vault_freeze_changed` | 0.0003820 |

| Invariant | Result on the deployed artifact |
| --- | --- |
| Shared pool | Deposited 100 XLM. Both member caps were 80 XLM, for 160 XLM against 100 XLM of liquidity. Member 1’s 70 XLM withdrawal settled and left 30 XLM. |
| Insufficient liquidity | A 35 XLM attempt against 30 XLM returned Contract #9 in simulation. Before and after state matched. |
| Backed bonus | A 25 XLM release settled against 30 XLM of liquid tokens. Reservations increased from zero to 25 XLM and unreserved liquidity fell to 5 XLM. Another 6 XLM reservation returned Contract #9 in simulation. |
| Protect reserved funds | A 6 XLM admin withdrawal returned Contract #11 in simulation. The 5 XLM unreserved recovery later settled while frozen. The vault retained all 25 XLM reserved for Member 2. |
| Pause and freeze | Pause, unpause, freeze and unfreeze settled. Unsigned member withdrawals returned Contract #7 while paused and Contract #6 while frozen. |
| Admin and member authorization | Correct-source unsigned controls succeeded. Enforcing the same entries with Member 1 as the wrong source returned Auth InvalidAction for both calls. |
| Bonus payout and reservation decrease | **Unverified on-chain.** The unsigned 25 XLM payout simulated successfully at ledger 6111465. Member 2’s consent and signature were unavailable. The reservation remains 25 XLM. |

| Unsigned attempt | Simulation ledger | Result | Snapshot ledgers before → after |
| --- | --- | --- | --- |
| Withdraw 35 with 30 available | 6111441 | `Contract #9` | 6111441 → 6111441 |
| Reserve an extra 6 with only 5 unreserved | 6111444 | `Contract #9` | 6111444 → 6111445 |
| Admin tries to withdraw 6 with only 5 unreserved | 6111445 | `Contract #11` | 6111445 → 6111446 |
| Member 1 attempts the admin withdrawal | 6111446 control, 6111447 rejection | `Auth InvalidAction` | 6111446 → 6111447 |
| Member 1 attempts Member 2’s withdrawal | 6111448 control, 6111448 rejection | `Auth InvalidAction` | 6111448 → 6111448 |
| Paused Member 2 tries to withdraw | 6111451 | `Contract #7` | 6111451 → 6111452 |
| Member 2 tries to withdraw from a frozen vault | 6111458 | `Contract #6` | 6111458 → 6111459 |

All seven rejections were unsigned simulations. Accounting and wallet balances matched before and after each attempt. At ledger `6111467`, the separate native token balance and the contract balance both showed **25 XLM** after a 100 XLM deposit, a 70 XLM member withdrawal and a 5 XLM admin recovery. The reservation rose from 0 to 25 XLM and stayed at 25 XLM after recovery. The vault still reserves the full bonus for Member 2. Freighter consent was unavailable. The unsigned payout was simulated, and no signature or submission occurred.

Cumulative actual fees were **2.9679101 XLM**, leaving **106.0322299 XLM** from the **109.0001400 XLM** cap. The actual deposit was **100 XLM**. The combined outlay was **102.9679101 XLM**. The full local verification suite passed after this proof.

### Member 2 payout follow-up

The existing Testnet vault and installed WASM hash were rechecked at ledger `6111539`. The designated recipient remains `GAK3MK3KF6GDKF5HA5JX5RFTBQVKJBXN6ZYGGIO7AZUPSAHM5ZP54UW6`. An unsigned withdrawal of 25 XLM for that recipient simulated successfully at ledger `6111539`, with a maximum quoted fee of **0.0015719 XLM**.

The simulation projected a 25 XLM credit to Member 2 before network fees, a 25 XLM decrease in reserves, and a 25 XLM increase in cumulative bonus withdrawals. Independent snapshots at ledgers `6111523` and `6111546` showed the actual balance and reservation still at 25 XLM. Member 2’s payout awaits real Freighter approval. It was unsigned and unsubmitted, with no payout receipt or post-payout state.

Horizon reconfirmed the 13 earlier fees. Actual cumulative fees remain **2.9679101 XLM**, with **106.0322299 XLM** remaining. This review added no fees or deposit. The full local verifier passed and reproduced the pinned hash.

### 2026-12-07 ledger and wallet status

At ledger `6116343`, the independent XLM balance and vault accounting still showed **25 XLM**, fully reserved for Member 2. The vault reconciled as `100 − 70 − 5 = 25 XLM`. The installed WASM and retrieved code bytes matched the pinned hash at ledger `6116351`.

The prior unsigned payout expired. Member 2 did not approve a payout in Freighter. The reservation remains outstanding, and no new payout was signed, submitted or included. Horizon reconfirmed the earlier fees of **2.9679101 XLM**, leaving **106.0322299 XLM** under that historical cap. This historical balance does not authorize another transaction. The complete local verifier reproduced the deployed hash.

---

## 8. Hardened-artifact Stellar Testnet full flagship proof (`d552788b`)

**Complete end-to-end Testnet flagship settled to zero balance.** Source commit `d552788b8f11eb22ee2c9a86ebf32b4a8e89317b`. Optimized WASM SHA-256 `87be49d8fb75e9b3c089fe92703b5c560bd61630ca229f36a814e7749588968c` (`22,560` bytes, 25 exported functions). Deployed contract ID `CBBB5FG36P2MRJCW7PP65GW74NXOHAAIMXXGGHUSQZVICHJRRJ6C4NOM` on Stellar Testnet (`Test SDF Network ; September 2015`, native XLM SAC `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`).

| Step | Action | Transaction hash |
| --- | --- | --- |
| 1 | Upload hardened WASM (`87be49d8...`) | [`851699ae...3f1f4b1b`](https://stellar.expert/explorer/testnet/tx/851699ae1784b16e27e2362ba2e43401df6b3c1cdff670d2f3c49d903f1f4b1b) |
| 2 | Deploy + atomic `__constructor(admin, XLM SAC)` | [`39971dea...42ba1237`](https://stellar.expert/explorer/testnet/tx/39971dea00a94b0b1b44d5104394dd2862f7f7e69c92854f3c56af3a42ba1237) |
| 3 | Fund 100 XLM (`1000000000` stroops) | [`d8053a8b...466c777c`](https://stellar.expert/explorer/testnet/tx/d8053a8b512b620a84d9e2574f443b05e27e370ba5a7b7d5a9bed4a466c777ce) |
| 4 | Configure Member 1 (cap 110 XLM / 3600s) | [`c3efe1d6...d158e3a0`](https://stellar.expert/explorer/testnet/tx/c3efe1d63161377bddbccf1247e5dd8a102ca3b75af3fd8ff98e6a0d158e3a00) |
| 5 | Configure Member 2 (cap 10 XLM / 3600s) | [`67cf3ba6...32952d13`](https://stellar.expert/explorer/testnet/tx/67cf3ba6344caa0f65f2e7768fa83b8a3837e636eff2850ef641f4a32952d135) |
| 6 | Member 1 withdraws 60 XLM | [`19136645...a79c4c76`](https://stellar.expert/explorer/testnet/tx/1913664557c947dc8f351255a50eb55ff94af8350eb98039003e5d5a79c4c762) |
| 7 | Member 2 withdraws 10 XLM | [`2dafc35a...4feb8f33`](https://stellar.expert/explorer/testnet/tx/2dafc35a900558c78158d8fc1bf158dc0a179d391dccb11a3b98ee4feb8f3320) |
| 8 | Admin reserves 25 XLM bonus for Member 2 | [`645a3698...58c0e12f`](https://stellar.expert/explorer/testnet/tx/645a369858bbe34d02f168e2183d35785f62c58b06a398a6a2718dee58c0e12f) |
| 9 | Freeze vault | [`c3876b7d...964243a5`](https://stellar.expert/explorer/testnet/tx/c3876b7d509e67b92fc9449750babd6da706c0eb0bfe0ec17050dc3d964243a5) |
| 10 | Frozen admin recovery of 5 XLM unreserved | [`5e73bad5...c45fef1`](https://stellar.expert/explorer/testnet/tx/5e73bad55156fe6933b529e536cb07666ff63537ccb8c5c57c484c906c45fef1) |
| 11 | Unfreeze vault | [`5aeb83ca...04a042a1`](https://stellar.expert/explorer/testnet/tx/5aeb83caf1801b8286dd0dfed4948f9bf575ea4c12385115f19eec1204a042a1) |
| 12 | Member 2 settles 25 XLM bonus payout | [`8e49570f...220548e`](https://stellar.expert/explorer/testnet/tx/8e49570f315bf28ddd3230f68a5e142518731de361b4473cc0778de4f220548e) |
| 13 | Two-step handover: `propose_admin` | [`96c907f4...201530ed`](https://stellar.expert/explorer/testnet/tx/96c907f45ed121b636602ec13ff7ffb41e880a71b2dc87c1ed707be3201530ed) |
| 14 | Two-step handover: `cancel_admin_transfer` | [`630b1156...79cbf96b`](https://stellar.expert/explorer/testnet/tx/630b1156086a0e08d0e4f95b372b8aba5b6e6eae07978432757908f79cbf96b0) |

Final on-chain `get_summary` reconciled to `current_balance = 0`, `available_for_admin_withdraw = 0`, `total_deposited = 1000000000`, `total_withdrawn = 950000000`, `total_bonus_withdrawn = 250000000`, `total_admin_withdrawn = 50000000`, `total_reserved_bonuses = 0`. These transactions were signed via Stellar CLI Testnet identities, not a live browser Freighter extension.
