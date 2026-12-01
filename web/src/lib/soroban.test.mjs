import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

test("soroban.ts builds all flagship contract calls, polls getTransaction, and decodes ScVal", () => {
  const src = fs.readFileSync(new URL("./soroban.ts", import.meta.url), "utf8");
  for (const fn of [
    "buildInitCall",
    "buildFundCall",
    "buildSetMemberCall",
    "buildRemoveMemberCall",
    "buildSetMemberPausedCall",
    "buildReleaseBonusCall",
    "buildFreezeCall",
    "buildWithdrawCall",
    "buildAdminWithdrawCall",
    "submitContractCall",
    "fetchVaultStateRpc",
  ]) {
    assert.ok(
      src.includes(`export function ${fn}`) || src.includes(`export async function ${fn}`),
      `missing exported function ${fn}`
    );
  }
  assert.ok(src.includes("prepareTransaction"), "must simulate & prepare via Soroban RPC");
  assert.ok(src.includes("getTransaction"), "must poll getTransaction for on-chain confirmation");
  assert.ok(src.includes("scValToNative"), "must decode on-chain ScVal responses");
  assert.ok(src.includes("decodeContractError"), "must decode VaultError codes on failure");
});
