export interface VaultSummaryView {
  admin: string;
  token: string;
  frozen: boolean;
  currentBalanceStroops: bigint;
  totalDepositedStroops: bigint;
  totalWithdrawnStroops: bigint;
  totalAdminWithdrawnStroops: bigint;
  totalReservedBonusesStroops: bigint;
  availableForAdminWithdrawStroops: bigint;
  memberCount: number;
}

export interface MemberAllowanceView {
  member: string;
  label: string;
  capPerPeriodStroops: bigint;
  periodSeconds: number;
  periodStartUnix: number;
  withdrawnInPeriodStroops: bigint;
  bonusBalanceStroops: bigint;
  paused: boolean;
}

export const STROOPS_PER_UNIT = 10_000_000n;
export const TOKEN_DECIMALS = 7;

export const VAULT_ERROR_MESSAGES: Record<number, string> = {
  1: "AlreadyInitialized: This vault contract has already been initialized.",
  2: "NotInitialized: Initialize this vault contract with init(admin, token) first.",
  3: "InvalidAmount: Amount must be strictly greater than zero.",
  4: "InvalidPeriod: Rolling period must be at least 3600 seconds (1 hour).",
  5: "MemberNotFound: Address is not registered as an active member in this vault.",
  6: "VaultFrozen: Withdrawals are blocked while the vault is frozen.",
  7: "MemberPaused: This member is currently paused by the vault administrator.",
  8: "AllowanceExceeded: Requested withdrawal exceeds remaining period allowance plus bonus.",
  9: "InsufficientVaultBalance: Vault token balance is lower than the requested amount.",
  10: "ArithmeticOverflow: Arithmetic overflow in contract accounting.",
  11: "InsufficientUnreservedBalance: Requested admin withdrawal dips into reserved member bonuses.",
  12: "InvalidAddress: Provided token or contract address is invalid.",
};

/**
 * Strictly parse a decimal token string (up to 7 decimal places) into integer stroops
 * without floating-point arithmetic.
 */
export function parseUsdcToStroops(raw: string): bigint {
  const trimmed = raw.trim();
  if (!/^\d+(\.\d{1,7})?$/.test(trimmed)) {
    throw new Error("Enter a valid positive decimal amount with up to 7 decimal places.");
  }
  const [wholePart, fracPart = ""] = trimmed.split(".");
  const paddedFrac = fracPart.padEnd(TOKEN_DECIMALS, "0");
  const stroops = BigInt(wholePart) * STROOPS_PER_UNIT + BigInt(paddedFrac);
  if (stroops <= 0n) {
    throw new Error("Amount must be greater than zero.");
  }
  return stroops;
}

/**
 * Compute how much of the current active rolling period has been withdrawn at `nowUnix`.
 */
export function computeActivePeriodUsed(
  member: MemberAllowanceView,
  nowUnix: number
): bigint {
  const periodExpired = nowUnix >= member.periodStartUnix + member.periodSeconds;
  return periodExpired ? 0n : member.withdrawnInPeriodStroops;
}

/**
 * Compute remaining withdrawable stroops for a member at `nowUnix`,
 * matching the on-chain rolling period reset logic in `contracts/kinvault`.
 */
export function computeRemainingAllowance(
  member: MemberAllowanceView,
  nowUnix: number
): bigint {
  const used = computeActivePeriodUsed(member, nowUnix);
  const periodRemaining =
    member.capPerPeriodStroops > used ? member.capPerPeriodStroops - used : 0n;
  return periodRemaining + member.bonusBalanceStroops;
}

export function formatUsdc(stroops: bigint): string {
  const negative = stroops < 0n;
  const abs = negative ? -stroops : stroops;
  const whole = abs / STROOPS_PER_UNIT;
  const frac = (abs % STROOPS_PER_UNIT).toString().padStart(TOKEN_DECIMALS, "0").slice(0, 2);
  return `${negative ? "-" : ""}$${whole.toString()}.${frac}`;
}

export function decodeContractError(rawMessage: string): string {
  const contractMatch = rawMessage.match(/Error\(Contract,\s*#(\d+)\)/);
  if (contractMatch) {
    const code = Number(contractMatch[1]);
    return VAULT_ERROR_MESSAGES[code] ?? `Contract error #${code}: ${rawMessage}`;
  }
  if (rawMessage.includes("Error(Auth, InvalidAction)")) {
    return "Authorization failed: connected wallet is not authorized to perform this action.";
  }
  return rawMessage;
}

export function isValidStellarPublicKey(value: string): boolean {
  return /^G[A-Z2-7]{55}$/.test(value.trim());
}

export function isValidContractId(value: string): boolean {
  return /^C[A-Z2-7]{55}$/.test(value.trim());
}
