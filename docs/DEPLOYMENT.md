# KinVault deployment and read-only verification

Use the [existing Testnet instance and reviewer test](EVIDENCE.md#local-reviewer-flagship) when reviewing KinVault. The verified token is the native Testnet XLM asset contract. Reading a vault through the web app needs a funded Testnet account for RPC preparation, but no signature or submitted transaction.

Build the locked artifact with `./scripts/build-wasm.sh`. Verify that artifact with `stellar contract info hash --wasm target/wasm32v1-none/release/kinvault.wasm`. Use the [contributor setup](../CONTRIBUTING.md) to build the web app or run the full local suite.

Deploying, initializing or funding a vault changes ledger state and can incur fees. The existing artifact has a public one-time initializer. Verify the configured administrator and exact token contract before sending any funds, and do not leave an uninitialized deployment exposed for use. Both Testnet scripts require explicit operator configuration. The historical demonstration script exercises allowances and uses unsigned simulations for rejected examples. The isolated WASM test is the shortest path to the full bonus lifecycle without a network write.

Check the RPC passphrase and wallet account before accepting anything in Freighter. Review the operation, recipient, amount and total fee, then verify confirmation and resulting balances through an independent ledger read. If confirmation is indeterminate, retain the hash and check archived transaction history before retrying.
