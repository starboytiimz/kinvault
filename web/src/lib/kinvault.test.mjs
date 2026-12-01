import test from "node:test";
import assert from "node:assert/strict";
import {
  computeActivePeriodUsed,
  computeRemainingAllowance,
  decodeContractError,
  formatUsdc,
  isValidContractId,
  isValidStellarPublicKey,
  parseUsdcToStroops,
  STROOPS_PER_UNIT,
} from "./kinvault.ts";

test("parseUsdcToStroops parses exact integer stroops without floating-point drift", () => {
  assert.equal(parseUsdcToStroops("1"), 10_000_000n);
  assert.equal(parseUsdcToStroops("25.50"), 255_000_000n);
  assert.equal(parseUsdcToStroops("0.0000001"), 1n);
  assert.equal(parseUsdcToStroops("123456.7890123"), 1_234_567_890_123n);

  for (const invalid of ["0", "0.00", "-5", "1.12345678", "abc", "", "1e5"]) {
    assert.throws(() => parseUsdcToStroops(invalid), `expected ${invalid} to throw`);
  }
});

test("formatUsdc formats positive, zero, and negative stroops cleanly", () => {
  assert.equal(formatUsdc(0n), "$0.00");
  assert.equal(formatUsdc(100n * STROOPS_PER_UNIT), "$100.00");
  assert.equal(formatUsdc(25_500_000n), "$2.55");
  assert.equal(formatUsdc(-12_340_000n), "-$1.23");
});

test("computeRemainingAllowance mirrors on-chain rolling period reset and bonus stacking", () => {
  const member = {
    member: "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
    label: "Tuition",
    capPerPeriodStroops: 100n * STROOPS_PER_UNIT,
    periodSeconds: 604800,
    periodStartUnix: 1000,
    withdrawnInPeriodStroops: 40n * STROOPS_PER_UNIT,
    bonusBalanceStroops: 10n * STROOPS_PER_UNIT,
    paused: false,
  };

  // Within period: 100 - 40 + 10 = 70
  assert.equal(computeActivePeriodUsed(member, 2000), 40n * STROOPS_PER_UNIT);
  assert.equal(computeRemainingAllowance(member, 2000), 70n * STROOPS_PER_UNIT);

  // 1 second before reset: still 70
  assert.equal(computeRemainingAllowance(member, 1000 + 604800 - 1), 70n * STROOPS_PER_UNIT);

  // At exact reset boundary: used resets to 0 -> 100 + 10 = 110
  assert.equal(computeActivePeriodUsed(member, 1000 + 604800), 0n);
  assert.equal(computeRemainingAllowance(member, 1000 + 604800), 110n * STROOPS_PER_UNIT);

  // Cap lowered below used mid-period clamps period remainder to 0 while keeping bonus
  const lowered = { ...member, capPerPeriodStroops: 20n * STROOPS_PER_UNIT };
  assert.equal(computeRemainingAllowance(lowered, 2000), 10n * STROOPS_PER_UNIT);
});

test("decodeContractError maps Soroban VaultError codes and Auth errors to clear messages", () => {
  assert.match(decodeContractError("HostError: Error(Contract, #8)"), /AllowanceExceeded/);
  assert.match(decodeContractError("HostError: Error(Contract, #7)"), /MemberPaused/);
  assert.match(decodeContractError("HostError: Error(Contract, #6)"), /VaultFrozen/);
  assert.match(decodeContractError("HostError: Error(Contract, #11)"), /InsufficientUnreservedBalance/);
  assert.match(decodeContractError("HostError: Error(Auth, InvalidAction)"), /Authorization failed/);
});

test("address validators accept valid StrKey formats and reject placeholders", () => {
  assert.equal(isValidStellarPublicKey("GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF"), true);
  assert.equal(isValidStellarPublicKey("GADMIN...HOUSEHOLD"), false);
  assert.equal(isValidContractId("CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4"), true);
  assert.equal(isValidContractId("CKINVAULT_TESTNET_DEMO"), false);
});
