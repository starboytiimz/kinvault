#![no_std]

pub mod errors;
pub mod events;
pub mod types;

#[cfg(test)]
mod test;

use errors::VaultError;
use events::{
    AdminTransferCancelled, AdminTransferProposed, AdminTransferred, AdminWithdrawn,
    AllowanceWithdrawn, BonusReleased, BonusWithdrawn, CapUpdated, MemberConfigured,
    MemberLabelUpdated, MemberPauseChanged, MemberRemoved, VaultFreezeChanged, VaultFunded,
    VaultInitialized,
};
use soroban_sdk::{contract, contractimpl, token, Address, Env, String, Vec};
use types::{DataKey, MemberAllowance, VaultConfig, VaultSummary};

pub const MIN_PERIOD_SECONDS: u64 = 3600; // 1 hour minimum rolling window
pub const TTL_THRESHOLD: u32 = 50_000;
pub const TTL_EXTEND_TO: u32 = 200_000;

fn refresh_vault_ttl(env: &Env) {
    let instance = env.storage().instance();
    let target = TTL_EXTEND_TO.min(env.storage().max_ttl());
    let threshold = TTL_THRESHOLD.min(target / 2);
    instance.extend_ttl(threshold, target);

    // Refresh the whole registry periodically so an idle member stays live
    // as long as the household continues using the vault.
    let now = env.ledger().sequence();
    let last_refresh: Option<u32> = instance.get(&DataKey::LastMemberTtlRefresh);
    if last_refresh.is_none_or(|last| now.saturating_sub(last) >= target - threshold) {
        let persistent = env.storage().persistent();
        for member in load_member_list(env).iter() {
            persistent.extend_ttl(&DataKey::Member(member), target, target);
        }
        instance.set(&DataKey::LastMemberTtlRefresh, &now);
    }
}

fn extend_member_ttl(env: &Env, key: &DataKey, threshold: u32) {
    let target = TTL_EXTEND_TO.min(env.storage().max_ttl());
    env.storage()
        .persistent()
        .extend_ttl(key, threshold.min(target), target);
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

fn subtract_amount(balance: i128, amount: i128) -> Result<i128, VaultError> {
    if amount < 0 || balance < amount {
        return Err(VaultError::ArithmeticUnderflow);
    }
    balance
        .checked_sub(amount)
        .ok_or(VaultError::ArithmeticUnderflow)
}

fn period_elapsed(allowance: &MemberAllowance, now: u64) -> bool {
    now.checked_sub(allowance.period_start)
        .is_some_and(|elapsed| elapsed >= allowance.period_seconds)
}

fn compute_period_remaining(cap_per_period: i128, used: i128) -> Result<i128, VaultError> {
    subtract_amount(cap_per_period, used.min(cap_per_period))
}

fn transfer_tokens(
    client: &token::Client<'_>,
    from: &Address,
    to: &Address,
    amount: i128,
) -> Result<(), VaultError> {
    // The token contract's error numbers overlap with KinVault's public errors.
    client
        .try_transfer(from, to, &amount)
        .map_err(|_| VaultError::TokenTransferFailed)?
        .map_err(|_| VaultError::TokenTransferFailed)
}

#[contract]
pub struct KinVaultContract;

#[contractimpl]
impl KinVaultContract {
    /// Atomically initialize a household allowance vault at deployment time, controlled by
    /// `admin` using SEP-41 `token`. All token amounts are denominated in the token's smallest
    /// integer unit (e.g., 7-decimal stroops where 1 unit = 10_000_000).
    pub fn __constructor(env: Env, admin: Address, token: Address) -> Result<(), VaultError> {
        if token == env.current_contract_address() || admin == env.current_contract_address() {
            return Err(VaultError::InvalidAddress);
        }

        let cfg = VaultConfig {
            admin: admin.clone(),
            token: token.clone(),
            frozen: false,
            total_deposited: 0,
            total_withdrawn: 0,
            total_bonus_withdrawn: 0,
            total_admin_withdrawn: 0,
            total_reserved_bonuses: 0,
        };
        env.storage().instance().set(&DataKey::Config, &cfg);
        env.storage()
            .instance()
            .set(&DataKey::MemberList, &Vec::<Address>::new(&env));
        refresh_vault_ttl(&env);

        VaultInitialized { admin, token }.publish(&env);
        Ok(())
    }

    /// Deposit funds into the household vault. Any account may fund the vault with its own auth.
    pub fn fund(env: Env, from: Address, amount: i128) -> Result<i128, VaultError> {
        if amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        if from == env.current_contract_address() {
            return Err(VaultError::InvalidAddress);
        }
        from.require_auth();

        let mut cfg = load_config(&env)?;
        let new_total_deposited = cfg
            .total_deposited
            .checked_add(amount)
            .ok_or(VaultError::ArithmeticOverflow)?;

        let client = token::Client::new(&env, &cfg.token);
        transfer_tokens(&client, &from, &env.current_contract_address(), amount)?;

        cfg.total_deposited = new_total_deposited;
        env.storage().instance().set(&DataKey::Config, &cfg);
        refresh_vault_ttl(&env);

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
        if member == env.current_contract_address() {
            return Err(VaultError::InvalidAddress);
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
        // A new entry needs enough TTL to reach the next registry refresh.
        extend_member_ttl(&env, &key, TTL_EXTEND_TO);

        let mut list = load_member_list(&env);
        if !list.contains(&member) {
            list.push_back(member.clone());
            env.storage().instance().set(&DataKey::MemberList, &list);
        }
        refresh_vault_ttl(&env);

        MemberConfigured {
            member,
            cap_per_period,
            period_seconds,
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
        cfg.total_reserved_bonuses = subtract_amount(cfg.total_reserved_bonuses, released_bonus)?;
        env.storage().instance().set(&DataKey::Config, &cfg);

        env.storage().persistent().remove(&key);

        let list = load_member_list(&env);
        let mut updated = Vec::new(&env);
        for existing in list.iter() {
            if existing != member {
                updated.push_back(existing);
            }
        }
        env.storage().instance().set(&DataKey::MemberList, &updated);
        refresh_vault_ttl(&env);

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
        subtract_amount(bal, cfg.total_reserved_bonuses)
    }

    /// Freeze or unfreeze all member withdrawals in an emergency.
    pub fn set_frozen(env: Env, frozen: bool) -> Result<(), VaultError> {
        let mut cfg = load_config(&env)?;
        cfg.admin.require_auth();
        cfg.frozen = frozen;
        env.storage().instance().set(&DataKey::Config, &cfg);
        refresh_vault_ttl(&env);

        VaultFreezeChanged {
            admin: cfg.admin,
            frozen,
        }
        .publish(&env);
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
        extend_member_ttl(&env, &key, TTL_THRESHOLD);
        refresh_vault_ttl(&env);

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

        let client = token::Client::new(&env, &cfg.token);
        let contract_bal = client.balance(&env.current_contract_address());
        let available_for_new_bonus = subtract_amount(contract_bal, cfg.total_reserved_bonuses)?;
        if bonus > available_for_new_bonus {
            return Err(VaultError::InsufficientVaultBalance);
        }

        cfg.total_reserved_bonuses = cfg
            .total_reserved_bonuses
            .checked_add(bonus)
            .ok_or(VaultError::ArithmeticOverflow)?;
        allowance.bonus_balance = allowance
            .bonus_balance
            .checked_add(bonus)
            .ok_or(VaultError::ArithmeticOverflow)?;

        env.storage().persistent().set(&key, &allowance);
        env.storage().instance().set(&DataKey::Config, &cfg);
        extend_member_ttl(&env, &key, TTL_THRESHOLD);
        refresh_vault_ttl(&env);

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
        let used = if period_elapsed(&allowance, now) {
            0
        } else {
            allowance.withdrawn_in_period
        };
        let period_rem = compute_period_remaining(allowance.cap_per_period, used)?;
        period_rem
            .checked_add(allowance.bonus_balance)
            .ok_or(VaultError::ArithmeticOverflow)
    }

    /// Withdraw up to the member's remaining rolling-period cap plus any approved bonus.
    /// The period allowance draws from unreserved funds first, then the member's own bonus.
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
        if period_elapsed(&allowance, now) {
            allowance.period_start = now;
            allowance.withdrawn_in_period = 0;
        }

        let period_rem =
            compute_period_remaining(allowance.cap_per_period, allowance.withdrawn_in_period)?;
        let minimum_bonus = subtract_amount(amount, amount.min(period_rem))?;
        if minimum_bonus > allowance.bonus_balance {
            return Err(VaultError::AllowanceExceeded);
        }

        let client = token::Client::new(&env, &cfg.token);
        let contract_bal = client.balance(&env.current_contract_address());
        if amount > contract_bal {
            return Err(VaultError::InsufficientVaultBalance);
        }

        let unreserved = subtract_amount(contract_bal, cfg.total_reserved_bonuses)?;
        let from_period = amount.min(period_rem).min(unreserved);
        let from_bonus = subtract_amount(amount, from_period)?;
        if from_bonus > allowance.bonus_balance {
            return Err(VaultError::InsufficientUnreservedBalance);
        }

        allowance.withdrawn_in_period = allowance
            .withdrawn_in_period
            .checked_add(from_period)
            .ok_or(VaultError::ArithmeticOverflow)?;
        allowance.bonus_balance = subtract_amount(allowance.bonus_balance, from_bonus)?;
        cfg.total_reserved_bonuses = subtract_amount(cfg.total_reserved_bonuses, from_bonus)?;
        cfg.total_bonus_withdrawn = cfg
            .total_bonus_withdrawn
            .checked_add(from_bonus)
            .ok_or(VaultError::ArithmeticOverflow)?;
        cfg.total_withdrawn = cfg
            .total_withdrawn
            .checked_add(amount)
            .ok_or(VaultError::ArithmeticOverflow)?;
        let remaining = subtract_amount(period_rem, from_period)?
            .checked_add(allowance.bonus_balance)
            .ok_or(VaultError::ArithmeticOverflow)?;

        transfer_tokens(&client, &env.current_contract_address(), &member, amount)?;

        env.storage().instance().set(&DataKey::Config, &cfg);
        env.storage().persistent().set(&key, &allowance);
        extend_member_ttl(&env, &key, TTL_THRESHOLD);
        refresh_vault_ttl(&env);

        AllowanceWithdrawn {
            member: member.clone(),
            amount,
        }
        .publish(&env);
        if from_bonus > 0 {
            BonusWithdrawn {
                member,
                amount: from_bonus,
            }
            .publish(&env);
        }
        Ok(remaining)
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

        let available_unreserved = subtract_amount(bal, cfg.total_reserved_bonuses)?;
        if amount > available_unreserved {
            return Err(VaultError::InsufficientUnreservedBalance);
        }

        let remaining_balance = subtract_amount(bal, amount)?;
        cfg.total_admin_withdrawn = cfg
            .total_admin_withdrawn
            .checked_add(amount)
            .ok_or(VaultError::ArithmeticOverflow)?;

        transfer_tokens(&client, &env.current_contract_address(), &cfg.admin, amount)?;

        env.storage().instance().set(&DataKey::Config, &cfg);
        refresh_vault_ttl(&env);

        AdminWithdrawn {
            admin: cfg.admin,
            amount,
        }
        .publish(&env);
        Ok(remaining_balance)
    }

    /// Propose a new vault administrator. The current admin retains sole control until the
    /// proposed recipient explicitly calls `accept_admin`.
    pub fn propose_admin(env: Env, new_admin: Address) -> Result<(), VaultError> {
        let cfg = load_config(&env)?;
        cfg.admin.require_auth();
        if new_admin == env.current_contract_address() || new_admin == cfg.admin {
            return Err(VaultError::InvalidAddress);
        }

        env.storage()
            .instance()
            .set(&DataKey::PendingAdmin, &new_admin);
        refresh_vault_ttl(&env);

        AdminTransferProposed {
            current_admin: cfg.admin,
            pending_admin: new_admin,
        }
        .publish(&env);
        Ok(())
    }

    /// Accept a pending administrator handover. Only the proposed recipient can authorize this.
    pub fn accept_admin(env: Env) -> Result<(), VaultError> {
        let mut cfg = load_config(&env)?;
        let pending_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .ok_or(VaultError::NoPendingAdmin)?;
        pending_admin.require_auth();

        let old_admin = cfg.admin.clone();
        cfg.admin = pending_admin.clone();
        env.storage().instance().set(&DataKey::Config, &cfg);
        env.storage().instance().remove(&DataKey::PendingAdmin);
        refresh_vault_ttl(&env);

        AdminTransferred {
            old_admin,
            new_admin: pending_admin,
        }
        .publish(&env);
        Ok(())
    }

    /// Cancel an unaccepted administrator transfer proposal.
    pub fn cancel_admin_transfer(env: Env) -> Result<(), VaultError> {
        let cfg = load_config(&env)?;
        cfg.admin.require_auth();
        let cancelled_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .ok_or(VaultError::NoPendingAdmin)?;

        env.storage().instance().remove(&DataKey::PendingAdmin);
        refresh_vault_ttl(&env);

        AdminTransferCancelled {
            admin: cfg.admin,
            cancelled_admin,
        }
        .publish(&env);
        Ok(())
    }

    /// Return the pending administrator address if a two-step handover is in progress.
    pub fn get_pending_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::PendingAdmin)
    }

    /// Return an aggregated vault summary combining config, live balance, solvency figures,
    /// and active member count.
    pub fn get_summary(env: Env) -> Result<VaultSummary, VaultError> {
        let cfg = load_config(&env)?;
        let client = token::Client::new(&env, &cfg.token);
        let current_balance = client.balance(&env.current_contract_address());
        let available_for_admin_withdraw =
            subtract_amount(current_balance, cfg.total_reserved_bonuses)?;
        let list = load_member_list(&env);
        Ok(VaultSummary {
            admin: cfg.admin,
            token: cfg.token,
            frozen: cfg.frozen,
            current_balance,
            total_deposited: cfg.total_deposited,
            total_withdrawn: cfg.total_withdrawn,
            total_bonus_withdrawn: cfg.total_bonus_withdrawn,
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
        extend_member_ttl(&env, &key, TTL_THRESHOLD);
        refresh_vault_ttl(&env);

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
        allowance
            .period_start
            .checked_add(allowance.period_seconds)
            .ok_or(VaultError::ArithmeticOverflow)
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
        allowance.label = new_label;
        env.storage().persistent().set(&key, &allowance);
        extend_member_ttl(&env, &key, TTL_THRESHOLD);
        refresh_vault_ttl(&env);

        MemberLabelUpdated {
            member,
            admin: cfg.admin,
        }
        .publish(&env);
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
