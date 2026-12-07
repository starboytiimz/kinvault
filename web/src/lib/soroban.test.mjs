import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:http";
import test from "node:test";
import * as sdk from "@stellar/stellar-sdk";
import {
  buildAcceptAdminCall, buildAdminWithdrawCall, buildCancelAdminTransferCall, buildFreezeCall,
  buildFundCall, buildInitCall, buildProposeAdminCall, buildReleaseBonusCall,
  buildRemoveMemberCall, buildSetMemberCall, buildSetMemberPausedCall, buildWithdrawCall,
  fetchVaultStateRpc, fetchVaultTtlDiagnostics, previewContractCallFee, refreshTransaction,
  submitContractCall,
} from "./soroban.ts";

const signer = sdk.Keypair.random();
const admin = signer.publicKey();
const member = sdk.Keypair.random().publicKey();
const contract = sdk.StrKey.encodeContract(Buffer.alloc(32, 1));
const token = sdk.StrKey.encodeContract(Buffer.alloc(32, 2));
const networkPassphrase = sdk.Networks.TESTNET;
const address = (value) => sdk.Address.fromString(value).toScVal();
const number = (value, type = "i128") => sdk.nativeToScVal(value, { type });
const str = (value) => sdk.nativeToScVal(value, { type: "string" });
const map = (values) => sdk.xdr.ScVal.scvMap(Object.entries(values).sort(([a], [b]) => a < b ? -1 : 1).map(([key, val]) =>
  new sdk.xdr.ScMapEntry({ key: sdk.xdr.ScVal.scvSymbol(key), val })
));
const transactionData = new sdk.SorobanDataBuilder().build().toXDR("base64");
const accountId = signer.xdrPublicKey();
const accountKey = sdk.xdr.LedgerKey.account(new sdk.xdr.LedgerKeyAccount({ accountId }));
const accountState = sdk.xdr.LedgerEntryData.account(new sdk.xdr.AccountEntry({
  accountId, balance: sdk.xdr.Int64.fromString("100000000"), seqNum: sdk.xdr.SequenceNumber.fromString("100"),
  numSubEntries: 0, flags: 0, homeDomain: "", thresholds: Buffer.alloc(4), signers: [],
  ext: new sdk.xdr.AccountEntryExt(0),
}));

function simulated(value, latestLedger = 500) {
  return { latestLedger, transactionData, minResourceFee: "100", results: [{ auth: [], xdr: value.toXDR("base64") }] };
}

async function startRpc(t, respond) {
  const server = createServer(async (req, res) => {
    try {
      let body = "";
      for await (const chunk of req) body += chunk;
      const { id, method, params } = JSON.parse(body);
      const isAccountLookup =
        method === "getLedgerEntries" &&
        Array.isArray(params?.keys) &&
        params.keys.length === 1 &&
        params.keys[0] === accountKey.toXDR("base64");
      const result = isAccountLookup ? {
        latestLedger: 500,
        entries: [{ key: accountKey.toXDR("base64"), xdr: accountState.toXDR("base64"), lastModifiedLedgerSeq: 499 }],
      } : method === "getNetwork" ? { passphrase: networkPassphrase } : await respond(method, params);
      res.setHeader("Content-Type", "application/json");
      res.end(JSON.stringify({ jsonrpc: "2.0", id, result }));
    } catch (error) {
      res.statusCode = 500;
      res.end(String(error));
    }
  });
  server.keepAliveTimeout = 60_000;
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  t.after(() => { server.closeAllConnections(); return new Promise((resolve) => server.close(resolve)); });
  return { contractId: contract, rpcUrl: `http://127.0.0.1:${server.address().port}`, networkPassphrase };
}

function invocation(xdr) {
  const tx = sdk.TransactionBuilder.fromXDR(xdr, networkPassphrase);
  return tx.operations[0].func.invokeContract();
}

test("decodes ledger-backed summary, token metadata and member allowance and retries mixed ledgers", async (t) => {
  const amount = 123456789012345678900n;
  let summaryReads = 0;
  const seen = new Set();
  const config = await startRpc(t, (method, params) => {
    assert.equal(method, "simulateTransaction");
    const invocationRead = invocation(params.transaction);
    const fn = String(invocationRead.functionName());
    seen.add(fn);
    switch (fn) {
      case "get_summary":
        summaryReads++;
        return simulated(map({
          admin: address(admin), token: address(token), frozen: sdk.xdr.ScVal.scvBool(false),
          current_balance: number(amount), total_deposited: number(amount), total_withdrawn: number(7n),
          total_bonus_withdrawn: number(3n), total_admin_withdrawn: number(0n), total_reserved_bonuses: number(20n),
          available_for_admin_withdraw: number(amount - 20n), member_count: number(1, "u32"),
        }));
      case "list_members": return simulated(sdk.xdr.ScVal.scvVec([address(member)]), summaryReads === 1 ? 501 : 500);
      case "symbol": return simulated(str("USDC"));
      case "decimals": return simulated(number(7, "u32"));
      case "remaining_allowance":
        assert.equal(sdk.scValToNative(invocationRead.args()[0]), member);
        return simulated(number(32n));
      case "get_member":
        return simulated(map({
          member: address(member), label: str("Books"), cap_per_period: number(30n),
          period_seconds: number(604800n, "u64"), bonus_balance: number(20n), paused: sdk.xdr.ScVal.scvBool(false),
        }));
      default: throw new Error(fn);
    }
  });
  const result = await fetchVaultStateRpc(config, admin);
  assert.equal(result.live, true, result.reason);
  assert.equal(summaryReads, 2);
  assert.equal(result.summary.currentBalanceStroops, amount);
  assert.equal(result.summary.totalBonusWithdrawnStroops, 3n);
  assert.deepEqual(result.token, { symbol: "USDC", decimals: 7 });
  assert.equal(result.members[0].remainingAllowanceStroops, 32n);
  assert.equal(result.members[0].periodSeconds, 604800n);
  assert.ok(seen.has("remaining_allowance"));
});

test("distinguishes uninitialized contracts from unavailable and stale RPC reads", async (t) => {
  let error = "HostError: Error(Contract, #2)";
  const config = await startRpc(t, () => ({ latestLedger: 500, error }));
  assert.equal((await fetchVaultStateRpc(config, admin)).uninitialized, true);
  error = "RPC unavailable";
  assert.equal((await fetchVaultStateRpc(config, admin)).uninitialized, false);
  const wrongNetwork = await fetchVaultStateRpc({ ...config, networkPassphrase: sdk.Networks.PUBLIC }, admin);
  assert.match(wrongNetwork.reason, /different network/);
});

test("encodes each flagship action with typed XDR, signs and submits, then confirms", async (t) => {
  const specs = [
    buildInitCall(contract, admin, token), buildFundCall(contract, admin, 1n),
    buildSetMemberCall(contract, admin, member, "Books", 80n, 604800n),
    buildSetMemberPausedCall(contract, admin, member, true),
    buildReleaseBonusCall(contract, admin, member, 4n), buildFreezeCall(contract, admin, true),
    buildWithdrawCall(contract, admin, 5n), buildRemoveMemberCall(contract, admin, member),
    buildAdminWithdrawCall(contract, admin, 6n),
    buildProposeAdminCall(contract, admin, member),
    buildAcceptAdminCall(contract, admin),
    buildCancelAdminTransferCall(contract, admin),
  ];
  let signedEnvelope;
  let submitted = 0;
  let checks = 0;
  const config = await startRpc(t, (method, params) => {
    if (method === "simulateTransaction") {
      const call = invocation(params.transaction);
      const spec = specs[submitted];
      assert.equal(String(call.functionName()), spec.method);
      assert.deepEqual(call.args().map((arg) => arg.switch().name),
        spec.args.map(({ type }) => ({ address: "scvAddress", i128: "scvI128", u64: "scvU64", string: "scvString", bool: "scvBool" })[type]));
      assert.deepEqual(call.args().map((arg) => String(sdk.scValToNative(arg))), spec.args.map(({ value }) => value));
      return simulated(number(0n));
    }
    if (method === "sendTransaction") {
      assert.equal(params.transaction, signedEnvelope);
      submitted++;
      return { status: "PENDING", hash: sdk.TransactionBuilder.fromXDR(signedEnvelope, networkPassphrase).hash().toString("hex") };
    }
    assert.equal(method, "getTransaction");
    if (++checks % 2 === 1) {
      return { status: "NOT_FOUND", latestLedgerCloseTime: 1 };
    }
    return {
      status: "SUCCESS", ledger: 501, envelopeXdr: signedEnvelope,
      resultMetaXdr: new sdk.xdr.TransactionMeta(0, []).toXDR("base64"),
      resultXdr: new sdk.xdr.TransactionResult({
        feeCharged: sdk.xdr.Int64.fromString("100"), result: sdk.xdr.TransactionResultResult.txSuccess([]),
        ext: new sdk.xdr.TransactionResultExt(0),
      }).toXDR("base64"),
    };
  });
  for (const spec of specs) {
    const result = await submitContractCall(config, spec, async (xdr, network, source) => {
      assert.equal(network, networkPassphrase);
      assert.equal(source, admin);
      const tx = sdk.TransactionBuilder.fromXDR(xdr, network);
      tx.sign(signer);
      signedEnvelope = tx.toXDR();
      return signedEnvelope;
    }, { attempts: 2, intervalMs: 0 });
    assert.equal(result.status, "CONFIRMED", result.error);
    assert.equal(result.ledger, 501);
  }
  assert.equal(submitted, specs.length);
  assert.equal(checks, specs.length * 2);
});

test("handles simulation failure, wallet cancellation and uncertain submission without resending", async (t) => {
  let mode = "simulation";
  let sends = 0;
  const config = await startRpc(t, (method) => {
    if (method === "simulateTransaction") {
      return mode === "simulation" ? { latestLedger: 500, error: "HostError: Error(Contract, #14)" } : simulated(number(0n));
    }
    if (method === "sendTransaction") {
      sends++;
      throw new Error("connection interrupted");
    }
    return { status: "NOT_FOUND", oldestLedger: 500, latestLedgerCloseTime: 4000000000 };
  });
  const spec = buildFundCall(contract, admin, 1n);
  const failSigning = () => { throw new Error("Wallet declined"); };
  assert.match((await submitContractCall(config, spec, failSigning)).error, /TokenTransferFailed/);
  mode = "send";
  assert.match((await submitContractCall(config, spec, failSigning)).error, /Wallet declined/);
  assert.match((await submitContractCall(config, spec, async (xdr) => xdr)).error, /unsigned/);
  assert.equal(sends, 0);
  const pending = await submitContractCall(config, spec, async (xdr) => {
    const tx = sdk.TransactionBuilder.fromXDR(xdr, networkPassphrase);
    tx.sign(signer);
    return tx.toXDR();
  }, { attempts: 1, intervalMs: 0 });
  assert.equal(pending.status, "PENDING");
  assert.match(pending.txHash, /^[a-f0-9]{64}$/);
  const refreshed = await refreshTransaction(config, pending);
  assert.equal(refreshed.status, "FAILED");
  assert.match(refreshed.error, /expired/);
  assert.equal(sends, 1);
});

test("keeps a receipt pending if an expired transaction has fallen outside RPC history", async (t) => {
  let oldestLedger = 502;
  let unavailable = true;
  const config = await startRpc(t, (method) => {
    assert.equal(method, "getTransaction");
    if (unavailable) throw new Error("RPC unavailable");
    return { status: "NOT_FOUND", oldestLedger, latestLedgerCloseTime: 2000 };
  });
  const pending = { status: "PENDING", txHash: "ab".repeat(32), expiresAt: 1000, preparedAtLedger: 500 };

  const interrupted = await refreshTransaction(config, pending);
  assert.equal(interrupted.status, "PENDING");
  assert.match(interrupted.error, /RPC could not confirm/);
  unavailable = false;
  const outsideHistory = await refreshTransaction(config, interrupted);
  assert.equal(outsideHistory.status, "PENDING");
  assert.equal(outsideHistory.txHash, pending.txHash);
  assert.match(outsideHistory.error, /history no longer covers/);
  oldestLedger = 501;
  assert.equal((await refreshTransaction(config, outsideHistory)).status, "FAILED");
});

test("maps terminal transaction diagnostics to the outer contract failure", async (t) => {
  const tx = new sdk.TransactionBuilder(new sdk.Account(admin, "100"), {
    fee: sdk.BASE_FEE, networkPassphrase,
  }).addOperation(new sdk.Contract(contract).call("fund", address(admin), number(1n)))
    .setTimeout(60).build();
  const diagnostic = new sdk.xdr.DiagnosticEvent({
    inSuccessfulContractCall: false,
    event: new sdk.xdr.ContractEvent({
      ext: new sdk.xdr.ExtensionPoint(0),
      type: sdk.xdr.ContractEventType.diagnostic(),
      body: new sdk.xdr.ContractEventBody(0, new sdk.xdr.ContractEventV0({
        topics: [sdk.xdr.ScVal.scvSymbol("error"), sdk.xdr.ScVal.scvError(sdk.xdr.ScError.sceContract(14))],
        data: sdk.xdr.ScVal.scvVoid(),
      })),
    }),
  });
  const config = await startRpc(t, () => ({
    status: "FAILED", ledger: 501, envelopeXdr: tx.toXDR(),
    resultMetaXdr: new sdk.xdr.TransactionMeta(0, []).toXDR("base64"),
    resultXdr: new sdk.xdr.TransactionResult({
      feeCharged: sdk.xdr.Int64.fromString("100"), result: sdk.xdr.TransactionResultResult.txFailed([]),
      ext: new sdk.xdr.TransactionResultExt(0),
    }).toXDR("base64"),
    diagnosticEventsXdr: [diagnostic.toXDR("base64")],
  }));
  const result = await refreshTransaction(config, {status: "PENDING", txHash: tx.hash().toString("hex")});
  assert.equal(result.status, "FAILED", result.error);
  assert.match(result.error, /TokenTransferFailed/);
});

test("previews Soroban resource and envelope fees before wallet signing and supports cancel", async (t) => {
  const spec = buildWithdrawCall(contract, admin, 250_000_000n);
  const config = await startRpc(t, (method) => {
    if (method === "simulateTransaction") return simulated(number(0n));
    return {};
  });
  const preview = await previewContractCallFee(config, spec);
  assert.equal(preview.latestLedger, 500);
  assert.equal(preview.minResourceFeeStroops, 100n);
  assert.equal(preview.maxEnvelopeFeeStroops, 200n);
  assert.equal(preview.method, "withdraw");

  let signCalled = false;
  const cancelled = await submitContractCall(
    config,
    spec,
    async () => {
      signCalled = true;
      return "";
    },
    { attempts: 1, intervalMs: 1 },
    () => false
  );
  assert.equal(signCalled, false);
  assert.equal(cancelled.status, "ERROR");
  assert.match(cancelled.error, /cancelled after fee preview/);
});

test("classifies vault instance and member TTL headroom as OK, LOW, or ARCHIVED", async (t) => {
  const member2 = sdk.Keypair.fromRawEd25519Seed(Buffer.alloc(32, 4)).publicKey();
  const contractAddr = sdk.Address.fromString(contract).toScVal().address();
  const instanceKey = sdk.xdr.LedgerKey.contractData(
    new sdk.xdr.LedgerKeyContractData({
      contract: contractAddr,
      key: sdk.xdr.ScVal.scvLedgerKeyContractInstance(),
      durability: sdk.xdr.ContractDataDurability.persistent(),
    })
  );
  const member1Key = sdk.xdr.LedgerKey.contractData(
    new sdk.xdr.LedgerKeyContractData({
      contract: contractAddr,
      key: sdk.xdr.ScVal.scvVec([
        sdk.xdr.ScVal.scvSymbol("Member"),
        sdk.Address.fromString(member).toScVal(),
      ]),
      durability: sdk.xdr.ContractDataDurability.persistent(),
    })
  );
  const validEntryXdr = new sdk.xdr.LedgerEntryData.contractData(
    new sdk.xdr.ContractDataEntry({
      ext: new sdk.xdr.ExtensionPoint(0),
      contract: contractAddr,
      key: sdk.xdr.ScVal.scvLedgerKeyContractInstance(),
      durability: sdk.xdr.ContractDataDurability.persistent(),
      val: sdk.xdr.ScVal.scvVoid(),
    })
  ).toXDR("base64");
  const config = await startRpc(t, (method) => {
    if (method === "getLedgerEntries") {
      return {
        latestLedger: 100_000,
        entries: [
          { key: instanceKey.toXDR("base64"), xdr: validEntryXdr, liveUntilLedgerSeq: 220_000, lastModifiedLedgerSeq: 99_000 },
          { key: member1Key.toXDR("base64"), xdr: validEntryXdr, liveUntilLedgerSeq: 110_000, lastModifiedLedgerSeq: 99_000 },
        ],
      };
    }
    return {};
  });
  const diag = await fetchVaultTtlDiagnostics(config, [member, member2]);
  assert.equal(diag.latestLedger, 100_000);
  assert.equal(diag.instance.status, "OK");
  assert.equal(diag.instance.remainingLedgers, 120_000);
  assert.equal(diag.members[0].status, "LOW");
  assert.equal(diag.members[0].remainingLedgers, 10_000);
  assert.equal(diag.members[1].status, "ARCHIVED");
  assert.equal(diag.members[1].remainingLedgers, 0);
  assert.match(diag.members[1].guidance, /restore/i);
  assert.equal(diag.needsAttention, true);
});
