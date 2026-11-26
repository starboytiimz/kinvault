# KinVault Deployment Guide

## 1. Build Optimized Contract WASM

```bash
./scripts/build-wasm.sh
```

## 2. Deploy to Stellar Testnet

```bash
stellar contract deploy \
  --wasm target/wasm32v1-none/release/kinvault.wasm \
  --source <ADMIN_KEY> \
  --network testnet
```

## 3. Initialize Vault with Testnet USDC SAC

```bash
stellar contract invoke \
  --id <CONTRACT_ID> \
  --source <ADMIN_KEY> \
  --network testnet \
  -- init --admin <ADMIN_ADDR> --token <USDC_SAC_ADDR>
```

## 4. Run Consumer Web App

```bash
cd web && npm install && npm run dev
```
