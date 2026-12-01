import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

test("kinvault soroban RPC builder exports typed contract call builders", () => {
  const src = fs.readFileSync(new URL("./soroban.ts", import.meta.url), "utf8");
  for (const fn of [
    "buildFundCall",
    "buildSetMemberCall",
    "buildWithdrawCall",
    "buildFreezeCall",
    "buildReleaseBonusCall",
    "simulateTransactionXdr",
    "submitContractCall",
    "fetchVaultSummaryRpc",
  ]) {
    assert.ok(src.includes(`export function ${fn}`) || src.includes(`export async function ${fn}`), `missing ${fn}`);
  }
  assert.ok(src.includes("https://soroban-testnet.stellar.org"));
  assert.ok(src.includes("simulateTransaction"));
  assert.ok(src.includes("prepareTransaction"));
  assert.ok(src.includes("stellar.expert/explorer/testnet/tx/"));
});
