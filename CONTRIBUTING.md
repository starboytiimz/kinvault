# Contributing to KinVault

## Local setup and checks

Use Rust 1.95.0, Stellar CLI 28.1.0 and Node.js 22.23.5 with npm. CI verifies the checksum of the prebuilt Linux Stellar CLI. See the [workflow](.github/workflows/ci.yml) for the download and expected digest.

```bash
rustup toolchain install 1.95.0 --profile minimal --target wasm32v1-none --component clippy --component rustfmt
export RUSTUP_TOOLCHAIN=1.95.0
stellar --version
node --version
./scripts/verify-all.sh
```

```bash
./scripts/build-wasm.sh
cargo test --locked --workspace
KINVAULT_RELEASE_WASM="$PWD/target/wasm32v1-none/release/kinvault.wasm" \
  cargo test --locked -p kinvault --test stage2 -- --include-ignored
npm --prefix web ci
npm --prefix web run typecheck
npm --prefix web test
npm --prefix web run build
npm --prefix web run dev
```

Use `./scripts/verify-all.sh contract` or `./scripts/verify-all.sh web` to run the corresponding CI job locally. Web tests use isolated wallet/RPC fixtures for writes. The release-WASM suite uses the Soroban host, with separate tests for actual token transfers, scoped authorization and restoration. The [evidence index](docs/EVIDENCE.md) explains the scope of each check.

## Contributor runway

- Build an activity view that reconciles events, amounts and confirmed transaction receipts, including incomplete RPC history.
- Add storage TTL inspection and recovery diagnostics without assuming that reads extend TTL.
- Expand browser and wallet compatibility coverage in a controlled environment with no public funds.
- Document and test token compatibility against actual issuer restrictions before widening support.

Keep ownership transfer, token behavior and deployment changes tied to a concrete failure case and compatibility tests. Repository approval and adding issues to a Drips Wave Program are separate steps.

## Governance and security

KinVault’s code and documentation use the [MIT License](LICENSE).

Avoid including secrets or personally identifying member labels in reports. Use GitHub's private vulnerability reporting if the owner enables it. The repository does not currently publish a dedicated disclosure contact.
