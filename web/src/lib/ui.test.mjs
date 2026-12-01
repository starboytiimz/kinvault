import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

test("kinvault page wires RPC sync, Freighter broadcast, and accessible ARIA tab controls", () => {
  const page = fs.readFileSync(new URL("../app/page.tsx", import.meta.url), "utf8");
  assert.ok(page.includes("fetchVaultSummaryRpc"));
  assert.ok(page.includes("submitContractCall"));
  assert.ok(page.includes('role="tablist"'));
  assert.ok(page.includes('role="tab"'));
  assert.ok(page.includes('aria-live="polite"'));
});
