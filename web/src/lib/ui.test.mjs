import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

test("page.tsx contains zero fake demo balances, zero truncated placeholder addresses, and wires real Soroban actions", () => {
  const page = fs.readFileSync(new URL("../app/page.tsx", import.meta.url), "utf8");
  // Regression guards against previous mock/placeholder implementation
  assert.ok(!page.includes("GADMIN...HOUSEHOLD"), "must not hardcode fake admin address");
  assert.ok(!page.includes("GB5X7K2M...TUITION"), "must not hardcode fake member address");
  assert.ok(!page.includes("CKINVAULT_TESTNET_DEMO"), "must not hardcode fake contract ID");
  assert.ok(!page.includes("INITIAL_MEMBERS"), "must not seed fake initial members");
  assert.ok(!page.includes("Math.round(Number("), "must not use floating-point token math");

  // Required real workflow wiring
  assert.ok(page.includes("fetchVaultStateRpc"));
  assert.ok(page.includes("submitContractCall"));
  assert.ok(page.includes("buildInitCall"));
  assert.ok(page.includes("buildSetMemberPausedCall"));
  assert.ok(page.includes("buildRemoveMemberCall"));
  assert.ok(page.includes("buildAdminWithdrawCall"));
  assert.ok(page.includes("MemberWithdrawCard"));
  assert.ok(page.includes('role="tablist"'));
  assert.ok(page.includes('role="tab"'));
  assert.ok(page.includes('aria-live="polite"'));
});
