import {
  decodeContractError,
  isValidContractId,
  isValidStellarPublicKey,
  MemberAllowanceView,
  VaultSummaryView,
} from "./kinvault";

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
  defaultTokenId: process.env.NEXT_PUBLIC_USDC_TOKEN_ID ?? "",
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
  | "admin_withdraw";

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
}

export interface VaultStateSyncResult {
  live: boolean;
  latestLedger?: number;
  summary?: VaultSummaryView;
  members?: MemberAllowanceView[];
  reason?: string;
}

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

export function createJsonRpcEnvelope(method: string, params: Record<string, unknown>) {
  return {
    jsonrpc: "2.0" as const,
    id: Date.now(),
    method,
    params,
  };
}

function getExplorerTxUrl(networkPassphrase: string, txHash: string): string {
  const network = networkPassphrase.includes("Public Global") ? "public" : "testnet";
  return `https://stellar.expert/explorer/${network}/tx/${txHash}`;
}

/**
 * Assemble, simulate, sign via Freighter, submit, and poll for on-chain confirmation
 * using `@stellar/stellar-sdk` Soroban RPC.
 */
export async function submitContractCall(
  config: SorobanNetworkConfig,
  spec: ContractCallSpec,
  signXdr: (xdr: string, networkPassphrase: string, address?: string) => Promise<string>
): Promise<SubmitResult> {
  const activeContractId = spec.contractId || config.contractId;
  if (!isValidContractId(activeContractId)) {
    return {
      status: "ERROR",
      error: "Configure a valid Soroban Contract ID (C...) before submitting transactions.",
    };
  }
  if (!isValidStellarPublicKey(spec.sourceAccount)) {
    return {
      status: "ERROR",
      error: "Connect a valid Stellar wallet (G...) before submitting transactions.",
    };
  }

  try {
    const sdk = await import("@stellar/stellar-sdk");
    const server = new sdk.rpc.Server(config.rpcUrl);
    const account = await server.getAccount(spec.sourceAccount);
    const contract = new sdk.Contract(activeContractId);

    const scArgs = spec.args.map((arg) => {
      switch (arg.type) {
        case "address":
          return sdk.Address.fromString(arg.value).toScVal();
        case "i128":
          return sdk.nativeToScVal(BigInt(arg.value), { type: "i128" });
        case "u64":
          return sdk.nativeToScVal(BigInt(arg.value), { type: "u64" });
        case "bool":
          return sdk.nativeToScVal(arg.value === "true", { type: "bool" });
        default:
          return sdk.nativeToScVal(arg.value, { type: "string" });
      }
    });

    const tx = new sdk.TransactionBuilder(account, {
      fee: sdk.BASE_FEE,
      networkPassphrase: config.networkPassphrase,
    })
      .addOperation(contract.call(spec.method, ...scArgs))
      .setTimeout(60)
      .build();

    const prepared = await server.prepareTransaction(tx);
    const signedXdr = await signXdr(
      prepared.toXDR(),
      config.networkPassphrase,
      spec.sourceAccount
    );
    const signedTx = sdk.TransactionBuilder.fromXDR(signedXdr, config.networkPassphrase);
    const sent = await server.sendTransaction(signedTx);

    if (sent.status === "ERROR") {
      return {
        status: "ERROR",
        error: decodeContractError(
          `Soroban RPC rejected submission${sent.errorResult ? `: ${String(sent.errorResult)}` : "."}`
        ),
      };
    }

    const explorerUrl = getExplorerTxUrl(config.networkPassphrase, sent.hash);

    // Poll getTransaction until terminal status (SUCCESS / FAILED) or timeout
    for (let attempt = 0; attempt < 20; attempt++) {
      await new Promise((resolve) => setTimeout(resolve, 1500));
      const txResp = await server.getTransaction(sent.hash);
      if (txResp.status === "SUCCESS") {
        return {
          status: "CONFIRMED",
          txHash: sent.hash,
          explorerUrl,
          ledger: txResp.ledger,
        };
      }
      if (txResp.status === "FAILED") {
        return {
          status: "FAILED",
          txHash: sent.hash,
          explorerUrl,
          ledger: txResp.ledger,
          error: "Transaction failed on-chain. Inspect the Stellar Expert receipt for details.",
        };
      }
    }

    return {
      status: "PENDING",
      txHash: sent.hash,
      explorerUrl,
      error: "Transaction submitted and still pending confirmation. Check Stellar Expert.",
    };
  } catch (err) {
    const raw = err instanceof Error ? err.message : String(err);
    return {
      status: "ERROR",
      error: decodeContractError(raw),
    };
  }
}

/**
 * Read-only Soroban RPC simulation that decodes `get_summary()`, `list_members()`,
 * and each active member's `get_member(addr)` record directly from on-chain state.
 */
export async function fetchVaultStateRpc(
  config: SorobanNetworkConfig,
  sourceAccount: string
): Promise<VaultStateSyncResult> {
  if (!isValidContractId(config.contractId)) {
    return {
      live: false,
      reason: "Enter a valid KinVault Contract ID (C...) to sync on-chain state.",
    };
  }
  if (!isValidStellarPublicKey(sourceAccount)) {
    return {
      live: false,
      reason: "Connect a funded Stellar Testnet wallet to query Soroban RPC.",
    };
  }

  try {
    const sdk = await import("@stellar/stellar-sdk");
    const server = new sdk.rpc.Server(config.rpcUrl);
    const account = await server.getAccount(sourceAccount);
    const contract = new sdk.Contract(config.contractId);

    const simulateRead = async (method: string, ...args: unknown[]) => {
      const tx = new sdk.TransactionBuilder(account, {
        fee: sdk.BASE_FEE,
        networkPassphrase: config.networkPassphrase,
      })
        .addOperation(contract.call(method, ...(args as [])))
        .setTimeout(30)
        .build();
      const sim = await server.simulateTransaction(tx);
      if ("error" in sim && sim.error) {
        throw new Error(String(sim.error));
      }
      const retval = "result" in sim ? sim.result?.retval : undefined;
      if (!retval) {
        throw new Error(`No return value from ${method}()`);
      }
      return {
        latestLedger: sim.latestLedger,
        value: sdk.scValToNative(retval),
      };
    };

    const summaryRes = await simulateRead("get_summary");
    const rawSummary = summaryRes.value as Record<string, unknown>;
    const summary: VaultSummaryView = {
      admin: String(rawSummary.admin),
      token: String(rawSummary.token),
      frozen: Boolean(rawSummary.frozen),
      currentBalanceStroops: BigInt(rawSummary.current_balance as bigint | number | string),
      totalDepositedStroops: BigInt(rawSummary.total_deposited as bigint | number | string),
      totalWithdrawnStroops: BigInt(rawSummary.total_withdrawn as bigint | number | string),
      totalAdminWithdrawnStroops: BigInt(
        rawSummary.total_admin_withdrawn as bigint | number | string
      ),
      totalReservedBonusesStroops: BigInt(
        rawSummary.total_reserved_bonuses as bigint | number | string
      ),
      availableForAdminWithdrawStroops: BigInt(
        rawSummary.available_for_admin_withdraw as bigint | number | string
      ),
      memberCount: Number(rawSummary.member_count),
    };

    const listRes = await simulateRead("list_members");
    const addresses = (listRes.value as unknown[]).map((addr) => String(addr));

    const members: MemberAllowanceView[] = [];
    for (const addr of addresses) {
      const mRes = await simulateRead("get_member", sdk.Address.fromString(addr).toScVal());
      const raw = mRes.value as Record<string, unknown>;
      members.push({
        member: String(raw.member),
        label: String(raw.label),
        capPerPeriodStroops: BigInt(raw.cap_per_period as bigint | number | string),
        periodSeconds: Number(raw.period_seconds),
        periodStartUnix: Number(raw.period_start),
        withdrawnInPeriodStroops: BigInt(raw.withdrawn_in_period as bigint | number | string),
        bonusBalanceStroops: BigInt(raw.bonus_balance as bigint | number | string),
        paused: Boolean(raw.paused),
      });
    }

    return {
      live: true,
      latestLedger: summaryRes.latestLedger,
      summary,
      members,
    };
  } catch (err) {
    const raw = err instanceof Error ? err.message : String(err);
    return {
      live: false,
      reason: decodeContractError(raw),
    };
  }
}
