import {
  refreshTransaction,
  type ContractCallSpec,
  type SorobanNetworkConfig,
  type SubmitResult,
} from "./soroban.ts";

export const RECEIPTS_STORAGE_KEY = "kinvault:receipts:v1";

export interface ReceiptRecord {
  id: string;
  action: string;
  summary: string;
  callSpec: ContractCallSpec;
  timestamp: string;
  result: SubmitResult;
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

const VALID_STATUSES = new Set(["CONFIRMED", "PENDING", "FAILED", "ERROR"]);

function isValidReceipt(item: unknown): item is ReceiptRecord {
  if (!item || typeof item !== "object") return false;
  const r = item as Record<string, unknown>;
  if (typeof r.id !== "string" || typeof r.action !== "string" || typeof r.summary !== "string") {
    return false;
  }
  if (typeof r.timestamp !== "string" || !r.callSpec || typeof r.callSpec !== "object") {
    return false;
  }
  const spec = r.callSpec as Record<string, unknown>;
  if (
    typeof spec.contractId !== "string" ||
    typeof spec.method !== "string" ||
    typeof spec.sourceAccount !== "string" ||
    !Array.isArray(spec.args)
  ) {
    return false;
  }
  if (!r.result || typeof r.result !== "object") return false;
  const res = r.result as Record<string, unknown>;
  return typeof res.status === "string" && VALID_STATUSES.has(res.status);
}

export function loadReceipts(storage: StorageLike | null | undefined): ReceiptRecord[] {
  if (!storage) return [];
  try {
    const raw = storage.getItem(RECEIPTS_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(isValidReceipt);
  } catch {
    return [];
  }
}

export function saveReceipts(
  storage: StorageLike | null | undefined,
  receipts: ReceiptRecord[]
): void {
  if (!storage) return;
  try {
    storage.setItem(RECEIPTS_STORAGE_KEY, JSON.stringify(receipts.slice(0, 50)));
  } catch {
    // Ignore storage quota errors without breaking the active session.
  }
}

export function hasBlockingPendingReceipt(
  receipts: ReceiptRecord[],
  contractId: string,
  sourceAccount: string | null | undefined
): boolean {
  return receipts.some(
    ({ callSpec, result }) =>
      result.status === "PENDING" &&
      (callSpec.contractId === contractId ||
        (Boolean(sourceAccount) && callSpec.sourceAccount === sourceAccount))
  );
}

export interface ReconcileReceiptsOutcome {
  receipts: ReceiptRecord[];
  changed: boolean;
  newlyConfirmedLedger?: number;
}

export async function reconcilePendingReceipts(
  config: SorobanNetworkConfig,
  receipts: ReceiptRecord[],
  storage?: StorageLike | null,
  refresh: typeof refreshTransaction = refreshTransaction
): Promise<ReconcileReceiptsOutcome> {
  let changed = false;
  let newlyConfirmedLedger: number | undefined;
  const updated: ReceiptRecord[] = [];

  for (const item of receipts) {
    if (item.result.status !== "PENDING" || !item.result.txHash) {
      updated.push(item);
      continue;
    }
    const next = await refresh(
      { ...config, contractId: item.callSpec.contractId },
      item.result
    );
    if (
      next.status !== item.result.status ||
      next.ledger !== item.result.ledger ||
      next.error !== item.result.error
    ) {
      changed = true;
      if (next.status === "CONFIRMED" && next.ledger !== undefined) {
        newlyConfirmedLedger =
          newlyConfirmedLedger === undefined
            ? next.ledger
            : Math.max(newlyConfirmedLedger, next.ledger);
      }
      updated.push({ ...item, result: next });
    } else {
      updated.push(item);
    }
  }

  if (changed) {
    saveReceipts(storage, updated);
  }
  return { receipts: updated, changed, newlyConfirmedLedger };
}
