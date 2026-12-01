#![no_std]

pub mod errors;
pub mod events;
pub mod types;

#[cfg(test)]
mod test;

use errors::VaultError;
use events::{
    AdminTransferred, AdminWithdrawn, AllowanceWithdrawn, BonusReleased, CapUpdated,
    MemberConfigured, MemberLabelUpdated, MemberPauseChanged, MemberRemoved, VaultFreezeChanged,
    VaultFunded, VaultInitialized,
};
use soroban_sdk::{contract, contractimpl, token, Address, Env, String, Vec};
use types::{DataKey, MemberAllowance, VaultConfig, VaultSummary};

pub const MIN_PERIOD_SECONDS: u64 = 3600; // 1 hour minimum rolling window
pub const TTL_THRESHOLD: u32 = 50_000;
pub const TTL_EXTEND_TO: u32 = 200_000;

fn extend_instance_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
}

fn extend_member_ttl(env: &Env, key: &DataKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

fn load_config(env: &Env) -> Result<VaultConfig, VaultError> {
    env.storage()
        .instance()
        .get(&DataKey::Config)
        .ok_or(VaultError::NotInitialized)
}

fn load_member_list(env: &Env) -> Vec<Address> {
    env.storage()
        .instance()
        .get(&DataKey::MemberList)
        .unwrap_or_else(|| Vec::new(env))
}

fn compute_period_remaining(cap_per_period: i128, used: i128) -> i128 {
    if cap_per_period > used {
        cap_per_period - used
    } else {
        0
    }
}

#[contract]
pub struct KinVaultContract;

#[contractimpl]
impl KinVaultContract {
    /// Initialize a household allowance vault controlled by `admin` using SEP-41 `token` (e.g. USDC).
    /// All token amounts in this contract are denominated in the token's smallest integer unit
    /// (e.g., 7-decimal stroops for Stellar USDC, where 1 USDC = 10_000_000).
    pub fn init(env: Env, admin: Address, token: Address) -> Result<(), VaultError> {
        if env.storage().instance().has(&DataKey::Config) {
            return Err(VaultError::AlreadyInitialized);
        }
        if token == env.current_contract_address() {
            return Err(VaultError::InvalidAddress);
        }
        admin.require_auth();

        let cfg = VaultConfig {
            admin: admin.clone(),
            token: token.clone(),
            frozen: false,
            total_deposited: 0,
            total_withdrawn: 0,
            total_admin_withdrawn: 0,
            total_reserved_bonuses: 0,
        };
        env.storage().instance().set(&DataKey::Config, &cfg);
        env.storage()
            .instance()
            .set(&DataKey::MemberList, &Vec::<Address>::new(&env));
        extend_instance_ttl(&env);

        VaultInitialized { admin, token }.publish(&env);
        Ok(())
    }

    /// Deposit funds into the household vault. Any account may fund the vault with its own auth.
    pub fn fund(env: Env, from: Address, amount: i128) -> Result<i128, VaultError> {
        if amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        from.require_auth();

        let mut cfg = load_config(&env)?;
        let new_total_deposited = cfg
            .total_deposited
            .checked_add(amount)
            .ok_or(VaultError::ArithmeticOverflow)?;

        let client = token::Client::new(&env, &cfg.token);
        client.transfer(&from, env.current_contract_address(), &amount);

        cfg.total_deposited = new_total_deposited;
        env.storage().instance().set(&DataKey::Config, &cfg);
        extend_instance_ttl(&env);

        VaultFunded { from, amount }.publish(&env);
        Ok(client.balance(&env.current_contract_address()))
    }

    /// Register or update a family member's rolling allowance cap and period.
    pub fn set_member(
        env: Env,
        member: Address,
        label: String,
        cap_per_period: i128,
        period_seconds: u64,
    ) -> Result<(), VaultError> {
        if cap_per_period <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        if period_seconds < MIN_PERIOD_SECONDS {
            return Err(VaultError::InvalidPeriod);
        }

        let cfg = load_config(&env)?;
        cfg.admin.require_auth();

        let now = env.ledger().timestamp();
        let key = DataKey::Member(member.clone());
        let existing: Option<MemberAllowance> = env.storage().persistent().get(&key);

        let allowance = match existing {
            Some(mut m) => {
                m.label = label;
                m.cap_per_period = cap_per_period;
                m.period_seconds = period_seconds;
                m
            }
            None => MemberAllowance {
                member: member.clone(),
                label,
                cap_per_period,
                period_seconds,
                period_start: now,
                withdrawn_in_period: 0,
                bonus_balance: 0,
                paused: false,
            },
        };

        env.storage().persistent().set(&key, &allowance);
        extend_member_ttl(&env, &key);

        let mut list = load_member_list(&env);
        if !list.contains(&member) {
            list.push_back(member.clone());
            env.storage().instance().set(&DataKey::MemberList, &list);
        }
        extend_instance_ttl(&env);

        MemberConfigured {
            member,
            cap_per_period,
        }
        .publish(&env);
        Ok(())
    }

    /// Remove a family member from the vault, pruning `MemberList` and releasing any unspent
    /// reserved bonus back to unreserved vault liquidity.
    pub fn remove_member(env: Env, member: Address) -> Result<(), VaultError> {
        let mut cfg = load_config(&env)?;
        cfg.admin.require_auth();

        let key = DataKey::Member(member.clone());
        let allowance: MemberAllowance = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(VaultError::MemberNotFound)?;

        let released_bonus = allowance.bonus_balance;
        if released_bonus > 0 {
            cfg.total_reserved_bonuses = cfg
                .total_reserved_bonuses
                .checked_sub(released_bonus)
                .ok_or(VaultError::ArithmeticOverflow)?;
            env.storage().instance().set(&DataKey::Config, &cfg);
        }

        env.storage().persistent().remove(&key);

        let list = load_member_list(&env);
        let mut updated = Vec::new(&env);
        for existing in list.iter() {
            if existing != member {
                updated.push_back(existing);
            }
        }
        env.storage().instance().set(&DataKey::MemberList, &updated);
        extend_instance_ttl(&env);

        MemberRemoved {
            member,
            released_bonus,
        }
        .publish(&env);
        Ok(())
    }

    /// Return current vault configuration and totals.
    pub fn get_vault(env: Env) -> Result<VaultConfig, VaultError> {
        load_config(&env)
    }

    /// Return a member's allowance record.
    pub fn get_member(env: Env, member: Address) -> Result<MemberAllowance, VaultError> {
        env.storage()
            .persistent()
            .get(&DataKey::Member(member))
            .ok_or(VaultError::MemberNotFound)
    }

    /// Return current token balance held by the vault contract.
    pub fn vault_balance(env: Env) -> Result<i128, VaultError> {
        let cfg = load_config(&env)?;
        let client = token::Client::new(&env, &cfg.token);
        Ok(client.balance(&env.current_contract_address()))
    }

    /// Return the unreserved token balance currently available for `admin_withdraw`.
    pub fn available_for_admin_withdraw(env: Env) -> Result<i128, VaultError> {
        let cfg = load_config(&env)?;
        let client = token::Client::new(&env, &cfg.token);
        let bal = client.balance(&env.current_contract_address());
        Ok(bal.saturating_sub(cfg.total_reserved_bonuses).max(0))
    }

    /// Freeze or unfreeze all member withdrawals in an emergency.
    pub fn set_frozen(env: Env, frozen: bool) -> Result<(), VaultError> {
        let mut cfg = load_config(&env)?;
        cfg.admin.require_auth();
        cfg.frozen = frozen;
        env.storage().instance().set(&DataKey::Config, &cfg);
        extend_instance_ttl(&env);

        VaultFreezeChanged { frozen }.publish(&env);
        Ok(())
    }

    /// Pause or resume withdrawals for an individual member.
    pub fn set_member_paused(env: Env, member: Address, paused: bool) -> Result<(), VaultError> {
        let cfg = load_config(&env)?;
        cfg.admin.require_auth();

        let key = DataKey::Member(member.clone());
        let mut allowance: MemberAllowance = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(VaultError::MemberNotFound)?;
        allowance.paused = paused;
        env.storage().persistent().set(&key, &allowance);
        extend_member_ttl(&env, &key);
        extend_instance_ttl(&env);

        MemberPauseChanged { member, paused }.publish(&env);
        Ok(())
    }

    /// Credit a one-off chore or emergency bonus to a member's withdrawable balance.
    /// Bonuses are backed obligations: the vault must hold enough token balance to cover all
    /// reserved bonuses including this release.
    pub fn release_bonus(env: Env, member: Address, bonus: i128) -> Result<i128, VaultError> {
        if bonus <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let mut cfg = load_config(&env)?;
        cfg.admin.require_auth();

        let key = DataKey::Member(member.clone());
        let mut allowance: MemberAllowance = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(VaultError::MemberNotFound)?;

        let new_reserved = cfg
            .total_reserved_bonuses
            .checked_add(bonus)
            .ok_or(VaultError::ArithmeticOverflow)?;
        let new_member_bonus = allowance
            .bonus_balance
            .checked_add(bonus)
            .ok_or(VaultError::ArithmeticOverflow)?;

        let client = token::Client::new(&env, &cfg.token);
        let contract_bal = client.balance(&env.current_contract_address());
        if new_reserved > contract_bal {
            return Err(VaultError::InsufficientVaultBalance);
        }

        allowance.bonus_balance = new_member_bonus;
        cfg.total_reserved_bonuses = new_reserved;

        env.storage().persistent().set(&key, &allowance);
        env.storage().instance().set(&DataKey::Config, &cfg);
        extend_member_ttl(&env, &key);
        extend_instance_ttl(&env);

        BonusReleased { member, bonus }.publish(&env);
        Ok(allowance.bonus_balance)
    }

    /// Calculate how much a member can currently withdraw (rolling period remainder + bonus).
    pub fn remaining_allowance(env: Env, member: Address) -> Result<i128, VaultError> {
        let allowance: MemberAllowance = env
            .storage()
            .persistent()
            .get(&DataKey::Member(member))
            .ok_or(VaultError::MemberNotFound)?;
        let now = env.ledger().timestamp();
        let used = if now >= allowance.period_start.saturating_add(allowance.period_seconds) {
            0
        } else {
            allowance.withdrawn_in_period
        };
        let period_rem = compute_period_remaining(allowance.cap_per_period, used);
        period_rem
            .checked_add(allowance.bonus_balance)
            .ok_or(VaultError::ArithmeticOverflow)
    }

    /// Withdraw up to the member's remaining rolling-period cap plus any approved bonus.
    /// Rolling period allowance is consumed before bonus balance.
    pub fn withdraw(env: Env, member: Address, amount: i128) -> Result<i128, VaultError> {
        if amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        member.require_auth();

        let mut cfg = load_config(&env)?;
        if cfg.frozen {
            return Err(VaultError::VaultFrozen);
        }

        let key = DataKey::Member(member.clone());
        let mut allowance: MemberAllowance = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(VaultError::MemberNotFound)?;
        if allowance.paused {
            return Err(VaultError::MemberPaused);
        }

        let now = env.ledger().timestamp();
        if now >= allowance.period_start.saturating_add(allowance.period_seconds) {
            allowance.period_start = now;
            allowance.withdrawn_in_period = 0;
        }

        let period_rem =
            compute_period_remaining(allowance.cap_per_period, allowance.withdrawn_in_period);
        let total_avail = period_rem
            .checked_add(allowance.bonus_balance)
            .ok_or(VaultError::ArithmeticOverflow)?;
        if amount > total_avail {
            return Err(VaultError::AllowanceExceeded);
        }

        let client = token::Client::new(&env, &cfg.token);
        let contract_bal = client.balance(&env.current_contract_address());
        if amount > contract_bal {
            return Err(VaultError::InsufficientVaultBalance);
        }

        // Compute all state transitions with checked math before external token transfer.
        let (new_withdrawn_in_period, new_bonus_balance, new_reserved_bonuses) =
            if amount <= period_rem {
                let next_used = allowance
                    .withdrawn_in_period
                    .checked_add(amount)
                    .ok_or(VaultError::ArithmeticOverflow)?;
                (next_used, allowance.bonus_balance, cfg.total_reserved_bonuses)
            } else {
                let from_bonus = amount
                    .checked_sub(period_rem)
                    .ok_or(VaultError::ArithmeticOverflow)?;
                let next_used = allowance
                    .withdrawn_in_period
                    .checked_add(period_rem)
                    .ok_or(VaultError::ArithmeticOverflow)?;
                let next_bonus = allowance
                    .bonus_balance
                    .checked_sub(from_bonus)
                    .ok_or(VaultError::ArithmeticOverflow)?;
                let next_reserved = cfg
                    .total_reserved_bonuses
                    .checked_sub(from_bonus)
                    .ok_or(VaultError::ArithmeticOverflow)?;
                (next_used, next_bonus, next_reserved)
            };

        let new_total_withdrawn = cfg
            .total_withdrawn
            .checked_add(amount)
            .ok_or(VaultError::ArithmeticOverflow)?;

        client.transfer(&env.current_contract_address(), &member, &amount);

        allowance.withdrawn_in_period = new_withdrawn_in_period;
        allowance.bonus_balance = new_bonus_balance;
        cfg.total_withdrawn = new_total_withdrawn;
        cfg.total_reserved_bonuses = new_reserved_bonuses;

        env.storage().instance().set(&DataKey::Config, &cfg);
        env.storage().persistent().set(&key, &allowance);
        extend_member_ttl(&env, &key);
        extend_instance_ttl(&env);

        AllowanceWithdrawn { member, amount }.publish(&env);
        Ok(total_avail - amount)
    }

    /// Return all currently active registered member addresses in this vault.
    pub fn list_members(env: Env) -> Vec<Address> {
        load_member_list(&env)
    }

    /// Allow the vault admin to reclaim unreserved funds back to their own address.
    /// Funds reserved for approved member bonuses cannot be withdrawn by the admin unless the
    /// corresponding member is removed or withdraws the bonus.
    /// Permitted while the vault is frozen to support emergency recovery of unreserved funds.
    pub fn admin_withdraw(env: Env, amount: i128) -> Result<i128, VaultError> {
        if amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let mut cfg = load_config(&env)?;
        cfg.admin.require_auth();

        let client = token::Client::new(&env, &cfg.token);
        let bal = client.balance(&env.current_contract_address());
        if amount > bal {
            return Err(VaultError::InsufficientVaultBalance);
        }

        let available_unreserved = bal.saturating_sub(cfg.total_reserved_bonuses).max(0);
        if amount > available_unreserved {
            return Err(VaultError::InsufficientUnreservedBalance);
        }

        let new_total_admin_withdrawn = cfg
            .total_admin_withdrawn
            .checked_add(amount)
            .ok_or(VaultError::ArithmeticOverflow)?;

        client.transfer(&env.current_contract_address(), &cfg.admin, &amount);

        cfg.total_admin_withdrawn = new_total_admin_withdrawn;
        env.storage().instance().set(&DataKey::Config, &cfg);
        extend_instance_ttl(&env);

        AdminWithdrawn {
            admin: cfg.admin,
            amount,
        }
        .publish(&env);
        Ok(bal - amount)
    }

    /// Transfer vault administration to a new household manager address.
    pub fn transfer_admin(env: Env, new_admin: Address) -> Result<(), VaultError> {
        let mut cfg = load_config(&env)?;
        cfg.admin.require_auth();

        let old_admin = cfg.admin.clone();
        cfg.admin = new_admin.clone();
        env.storage().instance().set(&DataKey::Config, &cfg);
        extend_instance_ttl(&env);

        AdminTransferred {
            old_admin,
            new_admin,
        }
        .publish(&env);
        Ok(())
    }

    /// Return an aggregated vault summary combining config, live balance, solvency figures,
    /// and active member count.
    pub fn get_summary(env: Env) -> Result<VaultSummary, VaultError> {
        let cfg = load_config(&env)?;
        let client = token::Client::new(&env, &cfg.token);
        let current_balance = client.balance(&env.current_contract_address());
        let available_for_admin_withdraw = current_balance
            .saturating_sub(cfg.total_reserved_bonuses)
            .max(0);
        let list = load_member_list(&env);
        Ok(VaultSummary {
            admin: cfg.admin,
            token: cfg.token,
            frozen: cfg.frozen,
            current_balance,
            total_deposited: cfg.total_deposited,
            total_withdrawn: cfg.total_withdrawn,
            total_admin_withdrawn: cfg.total_admin_withdrawn,
            total_reserved_bonuses: cfg.total_reserved_bonuses,
            available_for_admin_withdraw,
            member_count: list.len(),
        })
    }

    /// Update an existing member's rolling allowance cap without resetting their current period.
    pub fn update_cap(env: Env, member: Address, new_cap: i128) -> Result<(), VaultError> {
        if new_cap <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let cfg = load_config(&env)?;
        cfg.admin.require_auth();

        let key = DataKey::Member(member.clone());
        let mut allowance: MemberAllowance = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(VaultError::MemberNotFound)?;
        allowance.cap_per_period = new_cap;
        env.storage().persistent().set(&key, &allowance);
        extend_member_ttl(&env, &key);
        extend_instance_ttl(&env);

        CapUpdated { member, new_cap }.publish(&env);
        Ok(())
    }

    /// Return the Unix timestamp when a member's current rolling period resets.
    pub fn next_reset_timestamp(env: Env, member: Address) -> Result<u64, VaultError> {
        let allowance: MemberAllowance = env
            .storage()
            .persistent()
            .get(&DataKey::Member(member))
            .ok_or(VaultError::MemberNotFound)?;
        Ok(allowance.period_start.saturating_add(allowance.period_seconds))
    }

    /// Update a member's display label (e.g. "Tuition", "Groceries") without altering allowance state.
    pub fn update_member_label(
        env: Env,
        member: Address,
        new_label: String,
    ) -> Result<(), VaultError> {
        let cfg = load_config(&env)?;
        cfg.admin.require_auth();

        let key = DataKey::Member(member.clone());
        let mut allowance: MemberAllowance = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(VaultError::MemberNotFound)?;
        allowance.label = new_label.clone();
        env.storage().persistent().set(&key, &allowance);
        extend_member_ttl(&env, &key);
        extend_instance_ttl(&env);

        MemberLabelUpdated { member, new_label }.publish(&env);
        Ok(())
    }

    /// Return true if `member` is currently registered in this household vault.
    pub fn is_member(env: Env, member: Address) -> bool {
        env.storage().persistent().has(&DataKey::Member(member))
    }

    /// Return total number of currently active registered members in this vault.
    pub fn member_count(env: Env) -> u32 {
        Self::list_members(env).len()
    }
}
