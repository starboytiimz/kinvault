/**
 * Soroban RPC & XDR invocation builder for KinVault contracts.
 * Supports Testnet/Mainnet RPC endpoints, transaction assembly via @stellar/stellar-sdk,
 * and Freighter wallet signing.
 */

export interface SorobanNetworkConfig {
  rpcUrl: string;
  networkPassphrase: string;
  contractId: string;
}

export const TESTNET_CONFIG: SorobanNetworkConfig = {
  rpcUrl: "https://soroban-testnet.stellar.org",
  networkPassphrase: "Test SDF Network ; September 2015",
  contractId: process.env.NEXT_PUBLIC_KINVAULT_CONTRACT_ID ?? "",
};

export interface ContractCallSpec {
  contractId: string;
  method: "fund" | "set_member" | "release_bonus" | "set_frozen" | "withdraw";
  args: Array<{ type: "address" | "i128" | "u64" | "string" | "bool"; value: string }>;
  sourceAccount: string;
}

export interface RpcSimulationSummary {
  minResourceFee: string;
  latestLedger: number;
  estimatedXdrReady: boolean;
  error?: string;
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
  periodSeconds: number
): ContractCallSpec {
  if (capStroops <= 0n) {
    throw new Error("Cap must be positive stroops");
  }
  if (periodSeconds < 3600) {
    throw new Error("Period must be at least 3600 seconds");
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

export function createJsonRpcEnvelope(method: string, params: Record<string, unknown>) {
  return {
    jsonrpc: "2.0" as const,
    id: Date.now(),
    method,
    params,
  };
}

/**
 * Simulate an assembled base64 TransactionEnvelope XDR against a Soroban RPC endpoint.
 */
export async function simulateTransactionXdr(
  config: SorobanNetworkConfig,
  transactionXdr: string
): Promise<RpcSimulationSummary> {
  const res = await fetch(config.rpcUrl, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(createJsonRpcEnvelope("simulateTransaction", { transaction: transactionXdr })),
  });
  if (!res.ok) {
    throw new Error(`Soroban RPC HTTP ${res.status}`);
  }
  const payload = (await res.json()) as {
    result?: { minResourceFee?: string; latestLedger?: number; error?: string };
    error?: { message?: string };
  };
  if (payload.error) {
    return {
      minResourceFee: "0",
      latestLedger: 0,
      estimatedXdrReady: false,
      error: payload.error.message ?? "RPC error",
    };
  }
  return {
    minResourceFee: payload.result?.minResourceFee ?? "0",
    latestLedger: payload.result?.latestLedger ?? 0,
    estimatedXdrReady: !payload.result?.error,
    error: payload.result?.error,
  };
}
