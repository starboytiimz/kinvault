import { StrKey } from "@stellar/stellar-sdk";

export interface VaultSummaryView {
  admin: string;
  token: string;
  frozen: boolean;
  currentBalanceStroops: bigint;
  totalDepositedStroops: bigint;
  totalWithdrawnStroops: bigint;
  totalBonusWithdrawnStroops: bigint | null;
  totalAdminWithdrawnStroops: bigint;
  totalReservedBonusesStroops: bigint;
  availableForAdminWithdrawStroops: bigint;
  memberCount: number;
}

export interface MemberAllowanceView {
  member: string;
  label: string;
  capPerPeriodStroops: bigint;
  periodSeconds: bigint;
  bonusBalanceStroops: bigint;
  remainingAllowanceStroops: bigint;
  paused: boolean;
}

export interface TokenDisplay {
  decimals: number;
  symbol: string;
}

const MAX_I128 = (1n << 127n) - 1n;

export const VAULT_ERROR_MESSAGES: Record<number, string> = {
  1: "AlreadyInitialized: This vault has already been initialized.",
  2: "NotInitialized: Initialize this vault before using it.",
  3: "InvalidAmount: Enter an amount greater than zero.",
  4: "InvalidPeriod: The period must be at least one hour.",
  5: "MemberNotFound: This address is no longer an active vault member.",
  6: "VaultFrozen: Member withdrawals are blocked while the vault is frozen.",
  7: "MemberPaused: This member is paused.",
  8: "AllowanceExceeded: The request exceeds the member’s remaining allowance and bonus.",
  9: "InsufficientVaultBalance: The vault holds less than the requested amount.",
  10: "ArithmeticOverflow: The amount exceeds a contract accounting limit.",
  11: "InsufficientUnreservedBalance: The request would use funds reserved for other payouts.",
  12: "InvalidAddress: The address cannot be used for this vault action.",
  13: "ArithmeticUnderflow: The vault could not reconcile its balance and reservations.",
  14: "TokenTransferFailed: The token rejected the transfer. Check the token balance, trustline and transfer permissions.",
  15: "NoPendingAdmin: No administrator handover proposal is currently pending.",
};

export function parseTokenAmount(raw: string, decimals: number): bigint {
  const trimmed = raw.trim();
  const [whole, fraction = ""] = trimmed.split(".");
  if (!/^\d+(\.\d+)?$/.test(trimmed) || fraction.length > decimals) {
    throw new Error(`Enter a positive amount with up to ${decimals} decimal places.`);
  }
  const amount = BigInt(whole + fraction.padEnd(decimals, "0"));
  if (amount <= 0n) throw new Error("Amount must be greater than zero.");
  if (amount > MAX_I128) throw new Error("Amount exceeds the contract’s integer range.");
  return amount;
}

export function formatTokenAmount(amount: bigint, token: TokenDisplay): string {
  const scale = 10n ** BigInt(token.decimals);
  const abs = amount < 0n ? -amount : amount;
  const fraction = token.decimals
    ? (abs % scale).toString().padStart(token.decimals, "0").replace(/0+$/, "")
    : "";
  return `${amount < 0n ? "-" : ""}${abs / scale}${fraction ? "." + fraction : ""} ${token.symbol}`;
}

export function availableMemberWithdrawal(
  member: MemberAllowanceView,
  summary: VaultSummaryView
): bigint {
  if (summary.frozen || member.paused) return 0n;
  const regular = member.remainingAllowanceStroops - member.bonusBalanceStroops;
  const unreserved = summary.availableForAdminWithdrawStroops;
  return (regular < unreserved ? regular : unreserved) + member.bonusBalanceStroops;
}

export function getContractErrorCode(raw: string): number | undefined {
  const match = raw.match(/Error\(Contract,\s*#(\d+)\)/);
  return match ? Number(match[1]) : undefined;
}

export function decodeContractError(raw: string): string {
  const code = getContractErrorCode(raw);
  if (code !== undefined) return VAULT_ERROR_MESSAGES[code] ?? `Contract error #${code}: ${raw}`;
  if (raw.includes("Error(Auth, InvalidAction)")) {
    return "Authorization failed. Connect the account authorized for this action.";
  }
  return raw;
}

export function isValidStellarPublicKey(value: string): boolean {
  return StrKey.isValidEd25519PublicKey(value.trim());
}

export function isValidContractId(value: string): boolean {
  return StrKey.isValidContract(value.trim());
}
