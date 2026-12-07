import * as sdk from "@stellar/stellar-sdk";
import {
  decodeContractError,
  getContractErrorCode,
  isValidContractId,
  isValidStellarPublicKey,
  type MemberAllowanceView,
  type TokenDisplay,
  type VaultSummaryView,
} from "./kinvault.ts";

/**
 * Soroban RPC & XDR invocation builder for KinVault contracts.
 * Supports Testnet/Mainnet RPC endpoints, transaction assembly via @stellar/stellar-sdk,
 * Freighter wallet signing, and on-chain confirmation polling.
 */

export interface SorobanNetworkConfig {
  rpcUrl: string;
  networkPassphrase: string;
  contractId: string;
  defaultTokenId?: string;
}

export const TESTNET_CONFIG: SorobanNetworkConfig = {
  rpcUrl: process.env.NEXT_PUBLIC_STELLAR_RPC_URL ?? "https://soroban-testnet.stellar.org",
  networkPassphrase:
    process.env.NEXT_PUBLIC_STELLAR_NETWORK_PASSPHRASE ?? "Test SDF Network ; September 2015",
  contractId: process.env.NEXT_PUBLIC_KINVAULT_CONTRACT_ID ?? "",
  defaultTokenId:
    process.env.NEXT_PUBLIC_TOKEN_ID ?? process.env.NEXT_PUBLIC_USDC_TOKEN_ID ?? "",
};

export type KinVaultMethod =
  | "init"
  | "fund"
  | "set_member"
  | "remove_member"
  | "set_member_paused"
  | "release_bonus"
  | "set_frozen"
  | "withdraw"
  | "admin_withdraw"
  | "propose_admin"
  | "accept_admin"
  | "cancel_admin_transfer";

export interface ContractCallSpec {
  contractId: string;
  method: KinVaultMethod;
  args: Array<{ type: "address" | "i128" | "u64" | "string" | "bool"; value: string }>;
  sourceAccount: string;
}

export interface SubmitResult {
  status: "CONFIRMED" | "PENDING" | "FAILED" | "ERROR";
  txHash?: string;
  explorerUrl?: string;
  ledger?: number;
  error?: string;
  expiresAt?: number;
  preparedAtLedger?: number;
}

export interface FeePreview {
  latestLedger: number;
  minResourceFeeStroops: bigint;
  inclusionFeeStroops: bigint;
  maxEnvelopeFeeStroops: bigint;
  contractId: string;
  method: KinVaultMethod;
  sourceAccount: string;
}

export type TtlHealth = "OK" | "LOW" | "ARCHIVED";

export interface TtlEntryDiagnostic {
  label: string;
  address?: string;
  liveUntilLedger: number | null;
  remainingLedgers: number;
  status: TtlHealth;
  guidance: string;
}

export interface VaultTtlDiagnostics {
  latestLedger: number;
  thresholdLedgers: number;
  instance: TtlEntryDiagnostic;
  members: TtlEntryDiagnostic[];
  needsAttention: boolean;
}

export const TTL_WARN_THRESHOLD_LEDGERS = 50_000;

export function buildInitCall(
  contractId: string,
  admin: string,
  tokenId: string
): ContractCallSpec {
  return {
    contractId,
    method: "init",
    sourceAccount: admin,
    args: [
      { type: "address", value: admin },
      { type: "address", value: tokenId },
    ],
  };
}

export function buildFundCall(
  contractId: string,
  from: string,
  amountStroops: bigint
): ContractCallSpec {
  if (amountStroops <= 0n) {
    throw new Error("Fund amount must be positive stroops");
  }
  return {
    contractId,
    method: "fund",
    sourceAccount: from,
    args: [
      { type: "address", value: from },
      { type: "i128", value: amountStroops.toString() },
    ],
  };
}

export function buildSetMemberCall(
  contractId: string,
  admin: string,
  member: string,
  label: string,
  capStroops: bigint,
  periodSeconds: bigint
): ContractCallSpec {
  if (capStroops <= 0n) {
    throw new Error("Cap must be positive stroops");
  }
  if (periodSeconds < 3600n || periodSeconds > (1n << 64n) - 1n) {
    throw new Error("Period must be at least one hour and fit the contract’s u64 range.");
  }
  return {
    contractId,
    method: "set_member",
    sourceAccount: admin,
    args: [
      { type: "address", value: member },
      { type: "string", value: label },
      { type: "i128", value: capStroops.toString() },
      { type: "u64", value: String(periodSeconds) },
    ],
  };
}

export function buildRemoveMemberCall(
  contractId: string,
  admin: string,
  member: string
): ContractCallSpec {
  return {
    contractId,
    method: "remove_member",
    sourceAccount: admin,
    args: [{ type: "address", value: member }],
  };
}

export function buildSetMemberPausedCall(
  contractId: string,
  admin: string,
  member: string,
  paused: boolean
): ContractCallSpec {
  return {
    contractId,
    method: "set_member_paused",
    sourceAccount: admin,
    args: [
      { type: "address", value: member },
      { type: "bool", value: String(paused) },
    ],
  };
}

export function buildWithdrawCall(
  contractId: string,
  member: string,
  amountStroops: bigint
): ContractCallSpec {
  if (amountStroops <= 0n) {
    throw new Error("Withdraw amount must be positive stroops");
  }
  return {
    contractId,
    method: "withdraw",
    sourceAccount: member,
    args: [
      { type: "address", value: member },
      { type: "i128", value: amountStroops.toString() },
    ],
  };
}

export function buildAdminWithdrawCall(
  contractId: string,
  admin: string,
  amountStroops: bigint
): ContractCallSpec {
  if (amountStroops <= 0n) {
    throw new Error("Admin withdraw amount must be positive stroops");
  }
  return {
    contractId,
    method: "admin_withdraw",
    sourceAccount: admin,
    args: [{ type: "i128", value: amountStroops.toString() }],
  };
}

export function buildFreezeCall(
  contractId: string,
  admin: string,
  frozen: boolean
): ContractCallSpec {
  return {
    contractId,
    method: "set_frozen",
    sourceAccount: admin,
    args: [{ type: "bool", value: String(frozen) }],
  };
}

export function buildReleaseBonusCall(
  contractId: string,
  admin: string,
  member: string,
  bonusStroops: bigint
): ContractCallSpec {
  if (bonusStroops <= 0n) {
    throw new Error("Bonus amount must be positive stroops");
  }
  return {
    contractId,
    method: "release_bonus",
    sourceAccount: admin,
    args: [
      { type: "address", value: member },
      { type: "i128", value: bonusStroops.toString() },
    ],
  };
}

export function buildProposeAdminCall(
  contractId: string,
  admin: string,
  newAdmin: string
): ContractCallSpec {
  return {
    contractId,
    method: "propose_admin",
    sourceAccount: admin,
    args: [{ type: "address", value: newAdmin }],
  };
}

export function buildAcceptAdminCall(
  contractId: string,
  pendingAdmin: string
): ContractCallSpec {
  return {
    contractId,
    method: "accept_admin",
    sourceAccount: pendingAdmin,
    args: [],
  };
}

export function buildCancelAdminTransferCall(
  contractId: string,
  admin: string
): ContractCallSpec {
  return {
    contractId,
    method: "cancel_admin_transfer",
    sourceAccount: admin,
    args: [],
  };
}

function createRpc(config: SorobanNetworkConfig) {
  const { hostname } = new URL(config.rpcUrl);
  return new sdk.rpc.Server(config.rpcUrl, {
    allowHttp: hostname === "localhost" || hostname === "127.0.0.1" || hostname === "[::1]",
    timeout: 10_000,
  });
}

async function requireRpcNetwork(server: sdk.rpc.Server, config: SorobanNetworkConfig) {
  const { passphrase } = await server.getNetwork();
  if (passphrase !== config.networkPassphrase) {
    throw new Error("The Soroban RPC endpoint is on a different network from this vault.");
  }
}

function explorerUrl(networkPassphrase: string, hash: string): string | undefined {
  const network = networkPassphrase === sdk.Networks.PUBLIC ? "public"
    : networkPassphrase === sdk.Networks.TESTNET ? "testnet" : undefined;
  return network ? `https://stellar.expert/explorer/${network}/tx/${hash}` : undefined;
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "object" && error && "message" in error && typeof error.message === "string") {
    return error.message;
  }
  return String(error);
}

function transactionFailure(events: sdk.xdr.DiagnosticEvent[] | undefined, fallback: string) {
  for (const diagnostic of [...(events ?? [])].reverse()) {
    const topics = diagnostic.event().body().v0().topics();
    if (topics[0]?.switch() !== sdk.xdr.ScValType.scvSymbol() || String(topics[0].sym()) !== "error") continue;
    const value = topics[1];
    if (value?.switch() !== sdk.xdr.ScValType.scvError()) continue;
    const error = value.error();
    if (error.switch() === sdk.xdr.ScErrorType.sceContract()) {
      return decodeContractError(`Error(Contract, #${error.contractCode()})`);
    }
    if (error.switch() === sdk.xdr.ScErrorType.sceAuth()) {
      return decodeContractError("Error(Auth, InvalidAction)");
    }
  }
  return fallback;
}

async function lookupReceipt(
  server: sdk.rpc.Server,
  pending: SubmitResult
): Promise<SubmitResult> {
  if (!pending.txHash) return pending;
  try {
    const response = await server.getTransaction(pending.txHash);
    if (response.status === "SUCCESS") {
      return { ...pending, status: "CONFIRMED", ledger: response.ledger, error: undefined };
    }
    if (response.status === "FAILED") {
      return {
        ...pending, status: "FAILED", ledger: response.ledger,
        error: transactionFailure(response.diagnosticEventsXdr, "Transaction failed on-chain. See the transaction receipt for details."),
      };
    }
    if (pending.expiresAt && Number(response.latestLedgerCloseTime) > pending.expiresAt) {
      if (pending.preparedAtLedger === undefined || !Number.isInteger(response.oldestLedger) ||
          response.oldestLedger > pending.preparedAtLedger + 1) {
        return { ...pending, error: "RPC history no longer covers this transaction. Check an archive or explorer before retrying." };
      }
      return { ...pending, status: "FAILED", error: "Transaction expired without on-chain confirmation." };
    }
  } catch {
    return { ...pending, error: "RPC could not confirm the transaction. Check its status before retrying." };
  }
  return pending;
}

export async function refreshTransaction(config: SorobanNetworkConfig, pending: SubmitResult) {
  try {
    const server = createRpc(config);
    await requireRpcNetwork(server, config);
    return lookupReceipt(server, pending);
  } catch (error) {
    return { ...pending, error: errorMessage(error) };
  }
}

export type VaultStateSyncResult =
  | { live: true; latestLedger: number; summary: VaultSummaryView; members: MemberAllowanceView[]; token: TokenDisplay }
  | { live: false; reason: string; uninitialized?: boolean };

function buildContractArgs(spec: ContractCallSpec): sdk.xdr.ScVal[] {
  return spec.args.map(({ type, value }) => {
    switch (type) {
      case "address": return sdk.Address.fromString(value).toScVal();
      case "i128":
      case "u64": return sdk.nativeToScVal(BigInt(value), { type });
      case "bool": return sdk.nativeToScVal(value === "true", { type });
      case "string": return sdk.nativeToScVal(value, { type });
    }
  });
}

export async function previewContractCallFee(
  config: SorobanNetworkConfig,
  spec: ContractCallSpec
): Promise<FeePreview> {
  if (!isValidContractId(config.contractId) || spec.contractId !== config.contractId) {
    throw new Error("Sync the intended vault contract before estimating fees.");
  }
  if (!isValidStellarPublicKey(spec.sourceAccount)) {
    throw new Error("Connect a valid Stellar wallet before estimating fees.");
  }
  const server = createRpc(config);
  await requireRpcNetwork(server, config);
  const account = await server.getAccount(spec.sourceAccount);
  const contract = new sdk.Contract(config.contractId);
  const unsigned = new sdk.TransactionBuilder(account, {
    fee: sdk.BASE_FEE, networkPassphrase: config.networkPassphrase,
  }).addOperation(contract.call(spec.method, ...buildContractArgs(spec))).setTimeout(90).build();
  const simulation = await server.simulateTransaction(unsigned);
  if (sdk.rpc.Api.isSimulationError(simulation)) throw new Error(decodeContractError(simulation.error));
  const prepared = sdk.rpc.assembleTransaction(unsigned, simulation).build();
  const minResourceFeeStroops = BigInt(simulation.minResourceFee);
  const maxEnvelopeFeeStroops = BigInt(prepared.fee);
  const inclusionFeeStroops = maxEnvelopeFeeStroops > minResourceFeeStroops
    ? maxEnvelopeFeeStroops - minResourceFeeStroops
    : BigInt(sdk.BASE_FEE);
  return {
    latestLedger: simulation.latestLedger,
    minResourceFeeStroops,
    inclusionFeeStroops,
    maxEnvelopeFeeStroops,
    contractId: spec.contractId,
    method: spec.method,
    sourceAccount: spec.sourceAccount,
  };
}

function classifyTtl(
  label: string,
  liveUntilLedger: number | null,
  latestLedger: number,
  address?: string
): TtlEntryDiagnostic {
  if (liveUntilLedger === null || liveUntilLedger <= latestLedger) {
    return {
      label,
      address,
      liveUntilLedger,
      remainingLedgers: 0,
      status: "ARCHIVED",
      guidance: "Entry is archived or missing. Submit a Soroban restore transaction before mutating; read-only calls do not extend TTL.",
    };
  }
  const remainingLedgers = liveUntilLedger - latestLedger;
  if (remainingLedgers <= TTL_WARN_THRESHOLD_LEDGERS) {
    return {
      label,
      address,
      liveUntilLedger,
      remainingLedgers,
      status: "LOW",
      guidance: `TTL headroom (${remainingLedgers} ledgers) is below the ${TTL_WARN_THRESHOLD_LEDGERS}-ledger refresh threshold. A vault mutation will extend it; read-only sync does not.`,
    };
  }
  return {
    label,
    address,
    liveUntilLedger,
    remainingLedgers,
    status: "OK",
    guidance: `Live for ${remainingLedgers} ledgers (until ledger ${liveUntilLedger}).`,
  };
}

export async function fetchVaultTtlDiagnostics(
  config: SorobanNetworkConfig,
  memberAddresses: string[]
): Promise<VaultTtlDiagnostics> {
  if (!isValidContractId(config.contractId)) {
    throw new Error("Enter a valid KinVault contract ID to inspect storage TTL.");
  }
  const server = createRpc(config);
  await requireRpcNetwork(server, config);
  const contractAddr = sdk.Address.fromString(config.contractId).toScVal().address();
  const instanceKey = sdk.xdr.LedgerKey.contractData(
    new sdk.xdr.LedgerKeyContractData({
      contract: contractAddr,
      key: sdk.xdr.ScVal.scvLedgerKeyContractInstance(),
      durability: sdk.xdr.ContractDataDurability.persistent(),
    })
  );
  const memberKeys = memberAddresses.map((member) =>
    sdk.xdr.LedgerKey.contractData(
      new sdk.xdr.LedgerKeyContractData({
        contract: contractAddr,
        key: sdk.xdr.ScVal.scvVec([
          sdk.xdr.ScVal.scvSymbol("Member"),
          sdk.Address.fromString(member).toScVal(),
        ]),
        durability: sdk.xdr.ContractDataDurability.persistent(),
      })
    )
  );
  const response = await server.getLedgerEntries(instanceKey, ...memberKeys);
  const latestLedger = response.latestLedger;
  const byKey = new Map<string, number>();
  for (const entry of response.entries ?? []) {
    if (entry.liveUntilLedgerSeq !== undefined) {
      byKey.set(entry.key.toXDR("base64"), entry.liveUntilLedgerSeq);
    }
  }
  const instance = classifyTtl(
    "Vault instance",
    byKey.get(instanceKey.toXDR("base64")) ?? null,
    latestLedger
  );
  const members = memberAddresses.map((address, index) =>
    classifyTtl(
      `Member ${address.slice(0, 8)}...`,
      byKey.get(memberKeys[index].toXDR("base64")) ?? null,
      latestLedger,
      address
    )
  );
  return {
    latestLedger,
    thresholdLedgers: TTL_WARN_THRESHOLD_LEDGERS,
    instance,
    members,
    needsAttention:
      instance.status !== "OK" || members.some((entry) => entry.status !== "OK"),
  };
}

export async function submitContractCall(
  config: SorobanNetworkConfig,
  spec: ContractCallSpec,
  signXdr: (xdr: string, networkPassphrase: string, address: string) => Promise<string>,
  poll = { attempts: 16, intervalMs: 1500 },
  onFeePreview?: (preview: FeePreview) => void | Promise<boolean>
): Promise<SubmitResult> {
  if (!isValidContractId(config.contractId) || spec.contractId !== config.contractId) {
    return { status: "ERROR", error: "Sync the intended vault contract before submitting transactions." };
  }
  if (!isValidStellarPublicKey(spec.sourceAccount)) {
    return { status: "ERROR", error: "Connect a valid Stellar wallet before submitting transactions." };
  }

  let pending: SubmitResult | undefined;
  try {
    const server = createRpc(config);
    await requireRpcNetwork(server, config);
    const account = await server.getAccount(spec.sourceAccount);
    const contract = new sdk.Contract(config.contractId);
    const args = buildContractArgs(spec);

    const unsigned = new sdk.TransactionBuilder(account, {
      fee: sdk.BASE_FEE, networkPassphrase: config.networkPassphrase,
    }).addOperation(contract.call(spec.method, ...args)).setTimeout(90).build();
    const simulation = await server.simulateTransaction(unsigned);
    if (sdk.rpc.Api.isSimulationError(simulation)) throw new Error(simulation.error);
    const prepared = sdk.rpc.assembleTransaction(unsigned, simulation).build();
    if (onFeePreview) {
      const minResourceFeeStroops = BigInt(simulation.minResourceFee);
      const maxEnvelopeFeeStroops = BigInt(prepared.fee);
      const inclusionFeeStroops = maxEnvelopeFeeStroops > minResourceFeeStroops
        ? maxEnvelopeFeeStroops - minResourceFeeStroops
        : BigInt(sdk.BASE_FEE);
      const proceed = await onFeePreview({
        latestLedger: simulation.latestLedger,
        minResourceFeeStroops,
        inclusionFeeStroops,
        maxEnvelopeFeeStroops,
        contractId: spec.contractId,
        method: spec.method,
        sourceAccount: spec.sourceAccount,
      });
      if (proceed === false) {
        return { status: "ERROR", error: "Transaction cancelled after fee preview." };
      }
    }
    const signedXdr = await signXdr(prepared.toXDR(), config.networkPassphrase, spec.sourceAccount);
    const signed = sdk.TransactionBuilder.fromXDR(signedXdr, config.networkPassphrase);
    const hash = prepared.hash().toString("hex");
    if (signed.hash().toString("hex") !== hash || signed.signatures.length === 0) {
      return { status: "ERROR", error: "The wallet returned a different or unsigned transaction." };
    }

    pending = {
      status: "PENDING", txHash: hash, explorerUrl: explorerUrl(config.networkPassphrase, hash),
      expiresAt: Number(prepared.timeBounds?.maxTime),
      preparedAtLedger: simulation.latestLedger,
      error: "Awaiting on-chain confirmation. Check the receipt before retrying.",
    };
    const sent = await server.sendTransaction(signed);
    if (sent.status === "ERROR") {
      return { status: "ERROR", error: transactionFailure(sent.diagnosticEvents, "Soroban RPC rejected submission.") };
    }
    if (sent.status === "TRY_AGAIN_LATER") {
      return { status: "ERROR", error: "Soroban RPC did not accept this submission. Try again later." };
    }
    for (let attempt = 0; attempt < poll.attempts; attempt++) {
      if (attempt > 0) await new Promise((resolve) => setTimeout(resolve, poll.intervalMs));
      const result = await lookupReceipt(server, pending);
      if (result.status !== "PENDING" || result.error !== pending.error) return result;
      pending = result;
    }
    return pending;
  } catch (error) {
    if (pending) {
      return { ...pending, error: "Submission status is unknown. Check the receipt before retrying." };
    }
    return { status: "ERROR", error: decodeContractError(errorMessage(error)) };
  }
}

export async function fetchVaultStateRpc(
  config: SorobanNetworkConfig,
  sourceAccount: string,
  minimumLedger = 0
): Promise<VaultStateSyncResult> {
  if (!isValidContractId(config.contractId)) {
    return { live: false, reason: "Enter a valid KinVault contract ID to sync." };
  }
  if (!isValidStellarPublicKey(sourceAccount)) {
    return { live: false, reason: "Connect a funded Stellar wallet to query Soroban RPC." };
  }

  try {
    const server = createRpc(config);
    await requireRpcNetwork(server, config);
    const account = await server.getAccount(sourceAccount);
    const read = async (id: string, method: string, ...args: sdk.xdr.ScVal[]) => {
      const tx = new sdk.TransactionBuilder(new sdk.Account(account.accountId(), account.sequenceNumber()), {
        fee: sdk.BASE_FEE, networkPassphrase: config.networkPassphrase,
      }).addOperation(new sdk.Contract(id).call(method, ...args)).setTimeout(30).build();
      const result = await server.simulateTransaction(tx);
      if ("error" in result) throw new Error(result.error);
      if (!result.result) throw new Error(`No return value from ${method}.`);
      return { ledger: result.latestLedger, value: sdk.scValToNative(result.result.retval) };
    };

    for (let attempt = 0; attempt < 3; attempt++) {
      const summaryRead = await read(config.contractId, "get_summary").catch((error: unknown) => {
        const raw = errorMessage(error);
        if (getContractErrorCode(raw) === 2) return null;
        throw error;
      });
      if (!summaryRead) {
        return { live: false, reason: decodeContractError("Error(Contract, #2)"), uninitialized: true };
      }
      const raw = summaryRead.value;
      const summary: VaultSummaryView = {
        admin: raw.admin, token: raw.token, frozen: raw.frozen,
        currentBalanceStroops: BigInt(raw.current_balance),
        totalDepositedStroops: BigInt(raw.total_deposited),
        totalWithdrawnStroops: BigInt(raw.total_withdrawn),
        totalBonusWithdrawnStroops: raw.total_bonus_withdrawn == null ? null : BigInt(raw.total_bonus_withdrawn),
        totalAdminWithdrawnStroops: BigInt(raw.total_admin_withdrawn),
        totalReservedBonusesStroops: BigInt(raw.total_reserved_bonuses),
        availableForAdminWithdrawStroops: BigInt(raw.available_for_admin_withdraw),
        memberCount: Number(raw.member_count),
      };
      if (summaryRead.ledger < minimumLedger) continue;
      const [list, decimals, symbol] = await Promise.all([
        read(config.contractId, "list_members"), read(summary.token, "decimals"), read(summary.token, "symbol"),
      ]);
      if ([list, decimals, symbol].some((result) => result.ledger !== summaryRead.ledger)) continue;
      const addresses: string[] = list.value;
      const token: TokenDisplay = { decimals: decimals.value, symbol: symbol.value };
      if (!Number.isInteger(token.decimals) || token.decimals < 0 || token.decimals > 38 || typeof token.symbol !== "string") {
        throw new Error("This token has unsupported display metadata.");
      }
      if (addresses.length !== summary.memberCount || new Set(addresses).size !== addresses.length) {
        throw new Error("Vault member registry does not match the on-chain summary.");
      }
      const records = await Promise.all(addresses.map(async (address) => {
        const arg = sdk.Address.fromString(address).toScVal();
        return Promise.all([
          read(config.contractId, "get_member", arg), read(config.contractId, "remaining_allowance", arg),
        ]);
      }));
      if (records.some((reads) => reads.some((result) => result.ledger !== summaryRead.ledger))) continue;
      const members = records.map(([record, remaining], index): MemberAllowanceView => {
        const member = record.value;
        if (member.member !== addresses[index]) throw new Error("Member record address does not match the vault registry.");
        return {
          member: member.member, label: member.label, paused: member.paused,
          capPerPeriodStroops: BigInt(member.cap_per_period), periodSeconds: BigInt(member.period_seconds),
          bonusBalanceStroops: BigInt(member.bonus_balance), remainingAllowanceStroops: BigInt(remaining.value),
        };
      });
      const reservations = members.reduce((total, member) => total + member.bonusBalanceStroops, 0n);
      if (reservations !== summary.totalReservedBonusesStroops ||
          summary.currentBalanceStroops - reservations !== summary.availableForAdminWithdrawStroops ||
          members.some((member) => member.remainingAllowanceStroops < member.bonusBalanceStroops)) {
        throw new Error("Vault balances and reservations could not be reconciled.");
      }
      return { live: true, latestLedger: summaryRead.ledger, summary, members, token };
    }
    return { live: false, reason: "The vault changed ledgers while syncing. Try syncing again." };
  } catch (error) {
    const raw = errorMessage(error);
    return { live: false, reason: decodeContractError(raw), uninitialized: false };
  }
}
