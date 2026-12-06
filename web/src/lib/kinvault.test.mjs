import test from "node:test";
import assert from "node:assert/strict";
import { Keypair, StrKey } from "@stellar/stellar-sdk";
import {
  availableMemberWithdrawal, decodeContractError, formatTokenAmount, isValidContractId,
  isValidStellarPublicKey, parseTokenAmount,
} from "./kinvault.ts";

test("token amounts round-trip exactly at the configured precision and fit i128", () => {
  const token = { decimals: 7, symbol: "USDC" };
  for (const value of ["0.0000001", "12345678901234567890.7654321", "100"]) {
    const amount = parseTokenAmount(value, token.decimals);
    assert.equal(formatTokenAmount(amount, token), `${value} USDC`);
  }
  assert.equal(parseTokenAmount("42", 0), 42n);
  assert.equal(parseTokenAmount("0.01", 2), 1n);
  for (const value of ["", "1e2", "-1", "0", "0.12345678", "1.0.1", "170141183460469231731687303715884105728"]) {
    assert.throws(() => parseTokenAmount(value, 7));
  }
});

test("member availability combines unreserved allowance with only the member’s own bonus", () => {
  const member = { paused: false, remainingAllowanceStroops: 100n, bonusBalanceStroops: 20n };
  const summary = { frozen: false, availableForAdminWithdrawStroops: 10n };
  assert.equal(availableMemberWithdrawal(member, summary), 30n);
  assert.equal(availableMemberWithdrawal({ ...member, paused: true }, summary), 0n);
  assert.equal(availableMemberWithdrawal(member, { ...summary, frozen: true }), 0n);
  assert.equal(availableMemberWithdrawal(member, { ...summary, availableForAdminWithdrawStroops: 200n }), 100n);
});

test("maps Stage 1 and 2 errors without treating token rejections as liquidity errors", () => {
  assert.match(decodeContractError("HostError: Error(Contract, #11)"), /InsufficientUnreservedBalance/);
  assert.match(decodeContractError("HostError: Error(Contract, #13)"), /ArithmeticUnderflow/);
  assert.match(decodeContractError("HostError: Error(Contract, #14)"), /TokenTransferFailed/);
  assert.match(decodeContractError("HostError: Error(Auth, InvalidAction)"), /Authorization failed/);
});

test("validates the StrKey checksum and address type", () => {
  const address = Keypair.random().publicKey();
  const contract = StrKey.encodeContract(Buffer.alloc(32, 4));
  const corrupt = (key) => key.slice(0, -1) + (key.endsWith("A") ? "B" : "A");
  assert.equal(isValidStellarPublicKey(address), true);
  assert.equal(isValidContractId(contract), true);
  assert.equal(isValidStellarPublicKey(contract), false);
  assert.equal(isValidStellarPublicKey(corrupt(address)), false);
  assert.equal(isValidContractId(corrupt(contract)), false);
});
