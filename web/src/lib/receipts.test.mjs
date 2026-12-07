import test from "node:test";
import assert from "node:assert/strict";
import * as sdk from "@stellar/stellar-sdk";
import {
  hasBlockingPendingReceipt,
  loadReceipts,
  reconcilePendingReceipts,
  RECEIPTS_STORAGE_KEY,
  saveReceipts,
} from "./receipts.ts";
import { buildWithdrawCall } from "./soroban.ts";

const contract = sdk.StrKey.encodeContract(Buffer.alloc(32, 9));
const member = sdk.Keypair.fromRawEd25519Seed(Buffer.alloc(32, 3)).publicKey();
const baseConfig = {
  rpcUrl: "http://127.0.0.1:0",
  networkPassphrase: sdk.Networks.TESTNET,
  contractId: contract,
};

function memoryStorage() {
  const map = new Map();
  return {
    getItem(key) { return map.has(key) ? map.get(key) : null; },
    setItem(key, value) { map.set(key, value); },
    removeItem(key) { map.delete(key); },
  };
}

function pendingReceipt(txHash = "a".repeat(64)) {
  return {
    id: "rcpt-1",
    action: "withdraw",
    summary: "Withdraw 25 XLM",
    callSpec: buildWithdrawCall(contract, member, 250_000_000n),
    timestamp: "12:00:00",
    result: {
      status: "PENDING",
      txHash,
      expiresAt: 1000,
      preparedAtLedger: 500,
      error: "Awaiting on-chain confirmation.",
    },
  };
}

test("persists pending receipts across reload and blocks duplicate resends until reconciled", () => {
  const storage = memoryStorage();
  const initial = [pendingReceipt()];
  saveReceipts(storage, initial);

  // Simulate full browser reload reading from storage
  const reloaded = loadReceipts(storage);
  assert.equal(reloaded.length, 1);
  assert.equal(reloaded[0].result.status, "PENDING");
  assert.equal(hasBlockingPendingReceipt(reloaded, contract, member), true);
  assert.equal(hasBlockingPendingReceipt(reloaded, contract, null), true);

  // Corrupt storage degrades safely without throwing
  storage.setItem(RECEIPTS_STORAGE_KEY, "{not valid json");
  assert.deepEqual(loadReceipts(storage), []);
});

test("reconciles pending receipt to CONFIRMED on reload and unblocks future writes", async () => {
  const storage = memoryStorage();
  const initial = [pendingReceipt()];
  saveReceipts(storage, initial);

  const outcome = await reconcilePendingReceipts(
    baseConfig,
    loadReceipts(storage),
    storage,
    async (_cfg, pending) => ({ ...pending, status: "CONFIRMED", ledger: 512, error: undefined })
  );
  assert.equal(outcome.changed, true);
  assert.equal(outcome.newlyConfirmedLedger, 512);
  assert.equal(outcome.receipts[0].result.status, "CONFIRMED");
  assert.equal(hasBlockingPendingReceipt(outcome.receipts, contract, member), false);
  assert.equal(loadReceipts(storage)[0].result.status, "CONFIRMED");
});

test("reconciles pending receipt to FAILED on reload and unblocks writes with error", async () => {
  const storage = memoryStorage();
  saveReceipts(storage, [pendingReceipt()]);

  const outcome = await reconcilePendingReceipts(
    baseConfig,
    loadReceipts(storage),
    storage,
    async (_cfg, pending) => ({
      ...pending,
      status: "FAILED",
      ledger: 515,
      error: "AllowanceExceeded: The request exceeds the member’s remaining allowance and bonus.",
    })
  );
  assert.equal(outcome.changed, true);
  assert.equal(outcome.receipts[0].result.status, "FAILED");
  assert.match(outcome.receipts[0].result.error, /AllowanceExceeded/);
  assert.equal(hasBlockingPendingReceipt(outcome.receipts, contract, member), false);
});

test("keeps pending receipt blocking when RPC history is out-of-window after reload", async () => {
  const storage = memoryStorage();
  saveReceipts(storage, [pendingReceipt()]);

  const outcome = await reconcilePendingReceipts(
    baseConfig,
    loadReceipts(storage),
    storage,
    async (_cfg, pending) => ({
      ...pending,
      status: "PENDING",
      error: "RPC history no longer covers this transaction. Check an archive or explorer before retrying.",
    })
  );
  assert.equal(outcome.changed, true);
  assert.equal(outcome.receipts[0].result.status, "PENDING");
  assert.match(outcome.receipts[0].result.error, /RPC history no longer covers/);
  assert.equal(hasBlockingPendingReceipt(outcome.receipts, contract, member), true);
  assert.equal(loadReceipts(storage)[0].result.status, "PENDING");
});
