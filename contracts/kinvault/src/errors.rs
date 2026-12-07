use soroban_sdk::contracterror;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum VaultError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidAmount = 3,
    InvalidPeriod = 4,
    MemberNotFound = 5,
    VaultFrozen = 6,
    MemberPaused = 7,
    AllowanceExceeded = 8,
    InsufficientVaultBalance = 9,
    ArithmeticOverflow = 10,
    InsufficientUnreservedBalance = 11,
    InvalidAddress = 12,
    ArithmeticUnderflow = 13,
    TokenTransferFailed = 14,
    NoPendingAdmin = 15,
}
