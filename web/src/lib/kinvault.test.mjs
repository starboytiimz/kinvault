import assert from "node:assert/strict";

const STROOPS = 10_000_000n;
function computeRemaining(cap, used, bonus, start, period, now) {
  const effectiveUsed = now >= start + period ? 0n : used;
  const rem = cap > effectiveUsed ? cap - effectiveUsed : 0n;
  return rem + bonus;
}

assert.equal(computeRemaining(100n * STROOPS, 40n * STROOPS, 10n * STROOPS, 1000, 604800, 2000), 70n * STROOPS);
assert.equal(computeRemaining(100n * STROOPS, 100n * STROOPS, 5n * STROOPS, 1000, 604800, 605800), 105n * STROOPS);
console.log("kinvault web allowance math checks passed");
