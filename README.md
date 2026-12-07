# KinVault

KinVault is a Stellar Soroban vault for flexible spending by households that already use independent Stellar wallets. A trusted household administrator funds one pool and gives each member permission to withdraw up to a cap in each spending period.

The pool serves expenses with uneven timing. Members can draw without asking for a fresh transfer each time. A cap gives permission and does not set money aside. The sum of caps can exceed the pool, so claim order and actual liquidity matter. A backed bonus is different. The vault reserves tokens for that member until they withdraw the bonus or the administrator removes them. Deadline-critical bills need separate funding outside KinVault.

Soroban checks member authorization, spending caps, actual token balances, and bonus backing in the same transaction that moves the tokens. The admin can set caps, pause members, freeze member withdrawals and recover unreserved funds even while frozen. The admin cannot directly withdraw funds that back active bonuses. Member removal releases an unpaid bonus. The admin cannot take back tokens already paid to the member's wallet.

## Run and verify

Use Rust 1.95.0 with rustfmt, Clippy and the `wasm32v1-none` target, Stellar CLI 28.1.0, and Node.js 22.23.5 with npm.

```bash
./scripts/verify-all.sh
```

For a short reviewer walkthrough, run the [release-WASM flagship test](docs/EVIDENCE.md#local-reviewer-flagship). It executes the optimized contract with a Stellar Asset Contract in an isolated Soroban host and prints the balances and accounting before and after the bonus payout.

For the web app:

```bash
npm --prefix web ci
npm --prefix web run dev
```

Open localhost port 3000, enter the [existing Testnet contract ID](docs/EVIDENCE.md), and connect a funded desktop Freighter Testnet wallet. The app reads state from Stellar RPC. State inspection needs no transaction signature and does not spend funds. Use a vault ID and RPC you trust. Before any write, review the contract, token, account, operation, and fee in Freighter.

## Verified scope

The live evidence is for native **Testnet XLM**. The contract takes a compatible token contract address at atomic deployment (`__constructor`) and uses two-step admin handover (`propose_admin` and `accept_admin`). Native XLM proof does not establish support for a particular issued token or payment provider. Both local release-WASM execution and the live Stellar Testnet deployment (`CBBB5FG36P2MRJCW7PP65GW74NXOHAAIMXXGGHUSQZVICHJRRJ6C4NOM`, WASM `87be49d8...`) confirm two independent member withdrawals, backed bonus reservation, frozen unreserved recovery, and Member 2's settled 25 XLM bonus payout reconciling to 0. Real browser Freighter signing remains unverified.

There is no verified NGN route, verified production payment rail, independent household study, independent security audit, or production-readiness claim. [Evidence](docs/EVIDENCE.md) · [Known limitations](docs/KNOWN_LIMITATIONS.md)

- [Accounting model](docs/ACCOUNTING_MODEL.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Security model](docs/SECURITY.md)
- [Contributor setup](CONTRIBUTING.md)

## License

KinVault’s code and documentation are available under the [MIT License](LICENSE).
