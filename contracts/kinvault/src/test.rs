#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events, Ledger, MockAuth, MockAuthInvoke, storage::Instance, storage::Persistent},
    token::{Client as TokenClient, StellarAssetClient},
    Address, Env, IntoVal, String,
};

const USDC: i128 = 10_000_000;
const DAY: u64 = 86_400;
const WEEK: u64 = 7 * DAY;

fn setup_vault(
    env: &Env,
) -> (
    KinVaultContractClient<'_>,
    Address,
    Address,
    Address,
    TokenClient<'_>,
    StellarAssetClient<'_>,
) {
    let admin = Address::generate(env);
    let issuer = Address::generate(env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token_id = sac.address();
    let token_client = TokenClient::new(env, &token_id);
    let token_admin = StellarAssetClient::new(env, &token_id);

    let contract_id = env.register(KinVaultContract, ());
    let client = KinVaultContractClient::new(env, &contract_id);
    client.init(&admin, &token_id);

    (client, contract_id, admin, token_id, token_client, token_admin)
}

// ---------------------------------------------------------------------------
// 1. Vault Lifecycle & Initialization
// ---------------------------------------------------------------------------

#[test]
fn test_vault_init_validations_and_pre_init_rejections() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(KinVaultContract, ());
    let client = KinVaultContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token_id = sac.address();
    let member = Address::generate(&env);

    // Pre-init calls must return NotInitialized
    assert_eq!(client.try_get_vault(), Err(Ok(VaultError::NotInitialized)));
    assert_eq!(client.try_vault_balance(), Err(Ok(VaultError::NotInitialized)));
    assert_eq!(client.try_get_summary(), Err(Ok(VaultError::NotInitialized)));
    assert_eq!(
        client.try_available_for_admin_withdraw(),
        Err(Ok(VaultError::NotInitialized))
    );
    assert_eq!(
        client.try_fund(&admin, &(10 * USDC)),
        Err(Ok(VaultError::NotInitialized))
    );
    assert_eq!(
        client.try_set_member(&member, &String::from_str(&env, "Kid"), &(10 * USDC), &DAY),
        Err(Ok(VaultError::NotInitialized))
    );
    assert_eq!(
        client.try_set_frozen(&true),
        Err(Ok(VaultError::NotInitialized))
    );
    assert_eq!(
        client.try_admin_withdraw(&(10 * USDC)),
        Err(Ok(VaultError::NotInitialized))
    );
    assert_eq!(
        client.try_transfer_admin(&member),
        Err(Ok(VaultError::NotInitialized))
    );

    // Self-referential token address must be rejected
    assert_eq!(
        client.try_init(&admin, &contract_id),
        Err(Ok(VaultError::InvalidAddress))
    );

    // Valid init succeeds
    client.init(&admin, &token_id);
    let cfg = client.get_vault();
    assert_eq!(cfg.admin, admin);
    assert_eq!(cfg.token, token_id);
    assert!(!cfg.frozen);
    assert_eq!(cfg.total_deposited, 0);
    assert_eq!(cfg.total_withdrawn, 0);
    assert_eq!(cfg.total_admin_withdrawn, 0);
    assert_eq!(cfg.total_reserved_bonuses, 0);
    assert_eq!(client.member_count(), 0);

    // Double init must be rejected
    assert_eq!(
        client.try_init(&admin, &token_id),
        Err(Ok(VaultError::AlreadyInitialized))
    );
}

#[test]
fn test_fund_validations_and_third_party_contributions() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, admin, _tid, token, token_admin) = setup_vault(&env);
    let relative = Address::generate(&env);

    assert_eq!(client.try_fund(&admin, &0), Err(Ok(VaultError::InvalidAmount)));
    assert_eq!(
        client.try_fund(&admin, &(-5 * USDC)),
        Err(Ok(VaultError::InvalidAmount))
    );

    token_admin.mint(&admin, &(100 * USDC));
    token_admin.mint(&relative, &(50 * USDC));

    assert_eq!(client.fund(&admin, &(100 * USDC)), 100 * USDC);
    assert_eq!(client.fund(&relative, &(50 * USDC)), 150 * USDC);
    assert_eq!(client.vault_balance(), 150 * USDC);
    assert_eq!(token.balance(&admin), 0);
    assert_eq!(token.balance(&relative), 0);
    assert_eq!(client.get_vault().total_deposited, 150 * USDC);
}

// ---------------------------------------------------------------------------
// 2. Member Lifecycle & Membership Consistency (C1 Regression)
// ---------------------------------------------------------------------------

#[test]
fn test_member_removal_consistency_and_re_add() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_000_000);

    let (client, _cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    let m1 = Address::generate(&env);
    let m2 = Address::generate(&env);
    let m3 = Address::generate(&env);

    token_admin.mint(&admin, &(500 * USDC));
    client.fund(&admin, &(500 * USDC));

    client.set_member(&m1, &String::from_str(&env, "Tuition"), &(100 * USDC), &WEEK);
    client.set_member(&m2, &String::from_str(&env, "Groceries"), &(80 * USDC), &WEEK);
    client.set_member(&m3, &String::from_str(&env, "Transit"), &(40 * USDC), &DAY);

    // Updating existing member must not duplicate list entry
    client.set_member(&m2, &String::from_str(&env, "Food"), &(90 * USDC), &WEEK);
    assert_eq!(client.member_count(), 3);
    assert_eq!(client.get_summary().member_count, 3);
    assert_eq!(client.list_members().len(), 3);

    // Credit bonus to m2, then withdraw part of m2's cap
    client.release_bonus(&m2, &(25 * USDC));
    client.withdraw(&m2, &(30 * USDC));
    assert_eq!(client.get_vault().total_reserved_bonuses, 25 * USDC);
    assert_eq!(client.available_for_admin_withdraw(), 445 * USDC);

    // Remove m2: persistent record AND MemberList must both be updated, and bonus released
    client.remove_member(&m2);
    assert!(!client.is_member(&m2));
    assert_eq!(client.try_get_member(&m2), Err(Ok(VaultError::MemberNotFound)));
    assert_eq!(client.member_count(), 2);
    assert_eq!(client.get_summary().member_count, 2);

    let list = client.list_members();
    assert_eq!(list.len(), 2);
    assert!(list.contains(&m1));
    assert!(!list.contains(&m2));
    assert!(list.contains(&m3));

    // Unspent 25 USDC bonus from m2 must be released back to admin-available liquidity
    assert_eq!(client.get_vault().total_reserved_bonuses, 0);
    assert_eq!(client.available_for_admin_withdraw(), 470 * USDC);

    // Removing again must fail with MemberNotFound
    assert_eq!(
        client.try_remove_member(&m2),
        Err(Ok(VaultError::MemberNotFound))
    );

    // Re-adding m2 later starts a clean fresh allowance record
    env.ledger().with_mut(|l| l.timestamp = 1_050_000);
    client.set_member(&m2, &String::from_str(&env, "Rejoined"), &(60 * USDC), &WEEK);
    assert!(client.is_member(&m2));
    assert_eq!(client.member_count(), 3);
    assert_eq!(client.get_summary().member_count, 3);
    assert_eq!(client.list_members().len(), 3);

    let rec = client.get_member(&m2);
    assert_eq!(rec.withdrawn_in_period, 0);
    assert_eq!(rec.bonus_balance, 0);
    assert_eq!(rec.period_start, 1_050_000);
    assert!(!rec.paused);
    assert_eq!(client.remaining_allowance(&m2), 60 * USDC);
}

#[test]
fn test_member_validation_pause_cap_update_and_label() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 2_000_000);

    let (client, _cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    let unknown = Address::generate(&env);

    // Invalid caps and periods
    assert_eq!(
        client.try_set_member(&member, &String::from_str(&env, "Zero"), &0, &DAY),
        Err(Ok(VaultError::InvalidAmount))
    );
    assert_eq!(
        client.try_set_member(&member, &String::from_str(&env, "Neg"), &(-USDC), &DAY),
        Err(Ok(VaultError::InvalidAmount))
    );
    assert_eq!(
        client.try_set_member(&member, &String::from_str(&env, "Short"), &(10 * USDC), &3599),
        Err(Ok(VaultError::InvalidPeriod))
    );

    token_admin.mint(&admin, &(300 * USDC));
    client.fund(&admin, &(300 * USDC));
    client.set_member(&member, &String::from_str(&env, "Books"), &(100 * USDC), &DAY);
    assert_eq!(client.next_reset_timestamp(&member), 2_000_000 + DAY);

    // Withdraw 60 USDC, then lower cap to 40 USDC mid-period -> period remaining clamps to 0
    client.withdraw(&member, &(60 * USDC));
    client.update_cap(&member, &(40 * USDC));
    assert_eq!(client.remaining_allowance(&member), 0);
    assert_eq!(
        client.try_withdraw(&member, &1),
        Err(Ok(VaultError::AllowanceExceeded))
    );

    // Bonus still works even when period cap was lowered below used amount
    client.release_bonus(&member, &(15 * USDC));
    assert_eq!(client.remaining_allowance(&member), 15 * USDC);
    client.withdraw(&member, &(15 * USDC));
    assert_eq!(client.remaining_allowance(&member), 0);

    // Invalid cap update
    assert_eq!(
        client.try_update_cap(&member, &0),
        Err(Ok(VaultError::InvalidAmount))
    );
    assert_eq!(
        client.try_update_cap(&unknown, &(10 * USDC)),
        Err(Ok(VaultError::MemberNotFound))
    );

    // Pause / unpause
    client.set_member_paused(&member, &true);
    assert!(client.get_member(&member).paused);
    env.ledger().with_mut(|l| l.timestamp += DAY);
    assert_eq!(
        client.try_withdraw(&member, &(10 * USDC)),
        Err(Ok(VaultError::MemberPaused))
    );
    client.set_member_paused(&member, &false);
    client.withdraw(&member, &(10 * USDC));
    assert_eq!(client.remaining_allowance(&member), 30 * USDC);

    // Label update
    client.update_member_label(&member, &String::from_str(&env, "Books & Lab"));
    assert_eq!(
        client.get_member(&member).label,
        String::from_str(&env, "Books & Lab")
    );
    assert_eq!(
        client.try_update_member_label(&unknown, &String::from_str(&env, "X")),
        Err(Ok(VaultError::MemberNotFound))
    );
}

// ---------------------------------------------------------------------------
// 3. Allowance Enforcement, Period Boundaries & Arithmetic Safety
// ---------------------------------------------------------------------------

#[test]
fn test_rolling_allowance_exact_boundaries_and_multiple_withdrawals() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_000_000);

    let (client, _cid, admin, _tid, token, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);

    token_admin.mint(&admin, &(500 * USDC));
    client.fund(&admin, &(500 * USDC));
    client.set_member(&member, &String::from_str(&env, "Weekly"), &(100 * USDC), &WEEK);

    // Zero / negative withdraw rejected
    assert_eq!(
        client.try_withdraw(&member, &0),
        Err(Ok(VaultError::InvalidAmount))
    );
    assert_eq!(
        client.try_withdraw(&member, &(-1)),
        Err(Ok(VaultError::InvalidAmount))
    );

    // Multiple partial withdrawals accumulating to exact cap
    assert_eq!(client.withdraw(&member, &(25 * USDC)), 75 * USDC);
    assert_eq!(client.withdraw(&member, &(35 * USDC)), 40 * USDC);
    // 1 stroop above remaining allowance must fail with no state change
    assert_eq!(
        client.try_withdraw(&member, &(40 * USDC + 1)),
        Err(Ok(VaultError::AllowanceExceeded))
    );
    assert_eq!(client.remaining_allowance(&member), 40 * USDC);
    // Exact exhaustion succeeds
    assert_eq!(client.withdraw(&member, &(40 * USDC)), 0);
    assert_eq!(token.balance(&member), 100 * USDC);

    // 1 second BEFORE reset: still 0 remaining
    env.ledger().with_mut(|l| l.timestamp = 1_000_000 + WEEK - 1);
    assert_eq!(client.remaining_allowance(&member), 0);
    assert_eq!(
        client.try_withdraw(&member, &1),
        Err(Ok(VaultError::AllowanceExceeded))
    );

    // At EXACT reset timestamp: full cap restored
    env.ledger().with_mut(|l| l.timestamp = 1_000_000 + WEEK);
    assert_eq!(client.remaining_allowance(&member), 100 * USDC);
    assert_eq!(client.withdraw(&member, &(100 * USDC)), 0);
    assert_eq!(client.get_member(&member).period_start, 1_000_000 + WEEK);

    // Jumping across multiple periods resets cleanly
    env.ledger()
        .with_mut(|l| l.timestamp = 1_000_000 + 5 * WEEK + 123);
    assert_eq!(client.remaining_allowance(&member), 100 * USDC);
    client.withdraw(&member, &(50 * USDC));
    assert_eq!(
        client.get_member(&member).period_start,
        1_000_000 + 5 * WEEK + 123
    );
    assert_eq!(token.balance(&member), 250 * USDC);
}

#[test]
fn test_shared_pool_insufficient_liquidity_preserves_state() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_000_000);

    let (client, _cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    let m1 = Address::generate(&env);
    let m2 = Address::generate(&env);

    // Shared pool of 120 USDC serving two members each with 100 USDC weekly caps
    token_admin.mint(&admin, &(120 * USDC));
    client.fund(&admin, &(120 * USDC));
    client.set_member(&m1, &String::from_str(&env, "M1"), &(100 * USDC), &WEEK);
    client.set_member(&m2, &String::from_str(&env, "M2"), &(100 * USDC), &WEEK);

    client.withdraw(&m1, &(100 * USDC));
    assert_eq!(client.vault_balance(), 20 * USDC);

    // m2 has 100 USDC permission, but vault only holds 20 USDC -> explicit error, zero mutation
    assert_eq!(
        client.try_withdraw(&m2, &(30 * USDC)),
        Err(Ok(VaultError::InsufficientVaultBalance))
    );
    assert_eq!(client.get_member(&m2).withdrawn_in_period, 0);
    assert_eq!(client.remaining_allowance(&m2), 100 * USDC);
    assert_eq!(client.get_vault().total_withdrawn, 100 * USDC);

    // m2 can withdraw the available 20 USDC
    assert_eq!(client.withdraw(&m2, &(20 * USDC)), 80 * USDC);
    assert_eq!(client.vault_balance(), 0);
}

#[test]
fn test_arithmetic_overflow_guards() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_000_000);

    let (client, _cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);

    token_admin.mint(&admin, &(100 * USDC));
    client.fund(&admin, &(100 * USDC));
    client.set_member(&member, &String::from_str(&env, "Max"), &i128::MAX, &WEEK);

    // Adding a bonus when cap_per_period == i128::MAX overflows remaining_allowance
    client.release_bonus(&member, &1);
    assert_eq!(
        client.try_remaining_allowance(&member),
        Err(Ok(VaultError::ArithmeticOverflow))
    );
    assert_eq!(
        client.try_withdraw(&member, &1),
        Err(Ok(VaultError::ArithmeticOverflow))
    );

    // Attempting bonus overflow against existing reserved bonus
    assert_eq!(
        client.try_release_bonus(&member, &i128::MAX),
        Err(Ok(VaultError::ArithmeticOverflow))
    );
}

// ---------------------------------------------------------------------------
// 4. Bonus Accounting & Option A Admin Solvency Model
// ---------------------------------------------------------------------------

#[test]
fn test_option_a_backed_bonuses_and_admin_withdraw_solvency() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_000_000);

    let (client, _cid, admin, _tid, token, token_admin) = setup_vault(&env);
    let m1 = Address::generate(&env);
    let m2 = Address::generate(&env);

    token_admin.mint(&admin, &(200 * USDC));
    client.fund(&admin, &(200 * USDC));
    client.set_member(&m1, &String::from_str(&env, "M1"), &(50 * USDC), &WEEK);
    client.set_member(&m2, &String::from_str(&env, "M2"), &(50 * USDC), &WEEK);

    // Cannot release unbacked bonus exceeding vault liquidity
    assert_eq!(
        client.try_release_bonus(&m1, &(201 * USDC)),
        Err(Ok(VaultError::InsufficientVaultBalance))
    );
    assert_eq!(
        client.try_release_bonus(&m1, &0),
        Err(Ok(VaultError::InvalidAmount))
    );

    // Release 60 USDC bonus to m1 and 40 USDC bonus to m2 -> 100 USDC reserved
    assert_eq!(client.release_bonus(&m1, &(60 * USDC)), 60 * USDC);
    assert_eq!(client.release_bonus(&m2, &(40 * USDC)), 40 * USDC);

    // Cannot release another 101 USDC (would exceed 200 USDC balance)
    assert_eq!(
        client.try_release_bonus(&m1, &(101 * USDC)),
        Err(Ok(VaultError::InsufficientVaultBalance))
    );

    let summary = client.get_summary();
    assert_eq!(summary.current_balance, 200 * USDC);
    assert_eq!(summary.total_reserved_bonuses, 100 * USDC);
    assert_eq!(summary.available_for_admin_withdraw, 100 * USDC);

    // Admin cannot sweep into reserved bonuses
    assert_eq!(
        client.try_admin_withdraw(&(101 * USDC)),
        Err(Ok(VaultError::InsufficientUnreservedBalance))
    );
    // Admin cannot sweep above total vault balance
    assert_eq!(
        client.try_admin_withdraw(&(250 * USDC)),
        Err(Ok(VaultError::InsufficientVaultBalance))
    );

    // Admin can sweep unreserved 100 USDC (even while frozen for emergency recovery)
    client.set_frozen(&true);
    assert_eq!(client.admin_withdraw(&(100 * USDC)), 100 * USDC);
    assert_eq!(token.balance(&admin), 100 * USDC);
    assert_eq!(client.get_vault().total_admin_withdrawn, 100 * USDC);
    assert_eq!(client.available_for_admin_withdraw(), 0);

    // Unfreeze: m1 withdraws 70 USDC (50 period cap + 20 bonus -> 40 bonus remains)
    client.set_frozen(&false);
    client.withdraw(&m1, &(70 * USDC));
    assert_eq!(client.get_member(&m1).bonus_balance, 40 * USDC);
    assert_eq!(client.get_vault().total_reserved_bonuses, 80 * USDC);

    // Note: vault now holds 30 USDC while m1+m2 still have 80 USDC reserved bonuses because
    // m1 consumed 50 USDC from period cap. Admin still cannot withdraw anything (available == 0).
    assert_eq!(client.vault_balance(), 30 * USDC);
    assert_eq!(client.available_for_admin_withdraw(), 0);
    assert_eq!(
        client.try_admin_withdraw(&1),
        Err(Ok(VaultError::InsufficientUnreservedBalance))
    );
}

// ---------------------------------------------------------------------------
// 5. Authorization Tests (Negative & Cross-Actor)
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_init() {
    let env = Env::default();
    let contract_id = env.register(KinVaultContract, ());
    let client = KinVaultContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    env.set_auths(&[]);
    client.init(&admin, &sac.address());
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_fund() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    token_admin.mint(&admin, &(100 * USDC));
    env.set_auths(&[]);
    client.fund(&admin, &(50 * USDC));
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_set_member() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, _admin, _tid, _token, _token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    env.set_auths(&[]);
    client.set_member(&member, &String::from_str(&env, "Hack"), &(10 * USDC), &DAY);
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_remove_member() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, _admin, _tid, _token, _token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    client.set_member(&member, &String::from_str(&env, "Kid"), &(10 * USDC), &DAY);
    env.set_auths(&[]);
    client.remove_member(&member);
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_set_frozen() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, _admin, _tid, _token, _token_admin) = setup_vault(&env);
    env.set_auths(&[]);
    client.set_frozen(&true);
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_set_member_paused() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, _admin, _tid, _token, _token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    client.set_member(&member, &String::from_str(&env, "Kid"), &(10 * USDC), &DAY);
    env.set_auths(&[]);
    client.set_member_paused(&member, &true);
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_release_bonus() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    token_admin.mint(&admin, &(100 * USDC));
    client.fund(&admin, &(100 * USDC));
    client.set_member(&member, &String::from_str(&env, "Kid"), &(10 * USDC), &DAY);
    env.set_auths(&[]);
    client.release_bonus(&member, &(10 * USDC));
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_update_cap() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, _admin, _tid, _token, _token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    client.set_member(&member, &String::from_str(&env, "Kid"), &(10 * USDC), &DAY);
    env.set_auths(&[]);
    client.update_cap(&member, &(50 * USDC));
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_update_label() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, _admin, _tid, _token, _token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    client.set_member(&member, &String::from_str(&env, "Kid"), &(10 * USDC), &DAY);
    env.set_auths(&[]);
    client.update_member_label(&member, &String::from_str(&env, "Hacked"));
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_admin_withdraw() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    token_admin.mint(&admin, &(100 * USDC));
    client.fund(&admin, &(100 * USDC));
    env.set_auths(&[]);
    client.admin_withdraw(&(10 * USDC));
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_transfer_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, _admin, _tid, _token, _token_admin) = setup_vault(&env);
    let attacker = Address::generate(&env);
    env.set_auths(&[]);
    client.transfer_admin(&attacker);
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_member_cannot_withdraw_for_another_member() {
    let env = Env::default();
    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    env.mock_all_auths();
    let (client, cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    let member_a = Address::generate(&env);
    let member_b = Address::generate(&env);

    token_admin.mint(&admin, &(200 * USDC));
    client.fund(&admin, &(200 * USDC));
    client.set_member(&member_a, &String::from_str(&env, "A"), &(100 * USDC), &DAY);
    client.set_member(&member_b, &String::from_str(&env, "B"), &(100 * USDC), &DAY);

    // Only member_a signs, attempting to invoke withdraw(member_b, 20 USDC) -> MUST FAIL
    env.set_auths(&[]);
    client
        .mock_auths(&[MockAuth {
            address: &member_a,
            invoke: &MockAuthInvoke {
                contract: &cid,
                fn_name: "withdraw",
                args: (member_b.clone(), 20 * USDC).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .withdraw(&member_b, &(20 * USDC));
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_previous_admin_loses_privileges_after_transfer() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, cid, old_admin, _tid, _token, _token_admin) = setup_vault(&env);
    let new_admin = Address::generate(&env);

    client.transfer_admin(&new_admin);
    assert_eq!(client.get_vault().admin, new_admin);

    // Old admin signs set_frozen(true) -> MUST FAIL because new_admin is now required
    env.set_auths(&[]);
    client
        .mock_auths(&[MockAuth {
            address: &old_admin,
            invoke: &MockAuthInvoke {
                contract: &cid,
                fn_name: "set_frozen",
                args: (true,).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .set_frozen(&true);
}

#[test]
fn test_new_admin_succeeds_with_explicit_mock_auth() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, cid, _old_admin, _tid, _token, _token_admin) = setup_vault(&env);
    let new_admin = Address::generate(&env);

    client.transfer_admin(&new_admin);

    env.set_auths(&[]);
    client
        .mock_auths(&[MockAuth {
            address: &new_admin,
            invoke: &MockAuthInvoke {
                contract: &cid,
                fn_name: "set_frozen",
                args: (true,).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .set_frozen(&true);
    assert!(client.get_vault().frozen);
}

// ---------------------------------------------------------------------------
// 6. Storage TTL Lifecycle Tests (H1 Regression)
// ---------------------------------------------------------------------------

#[test]
fn test_storage_ttl_extended_across_all_mutation_paths() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| {
        l.timestamp = 1_000_000;
        l.sequence_number = 1_000;
        l.max_entry_ttl = 500_000;
    });

    let (client, cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    token_admin.mint(&admin, &(500 * USDC));

    let assert_instance_ttl_extended = |env: &Env| {
        let ttl = env.as_contract(&cid, || env.storage().instance().get_ttl());
        assert!(ttl >= TTL_EXTEND_TO, "instance TTL {ttl} < {TTL_EXTEND_TO}");
    };
    let assert_member_ttl_extended = |env: &Env, m: &Address| {
        let ttl = env.as_contract(&cid, || {
            env.storage().persistent().get_ttl(&DataKey::Member(m.clone()))
        });
        assert!(ttl >= TTL_EXTEND_TO, "member TTL {ttl} < {TTL_EXTEND_TO}");
    };

    // init extended instance TTL
    assert_instance_ttl_extended(&env);

    // Advance ledger close to threshold (160_000 ledgers -> remaining TTL = 40_000 < 50_000)
    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.fund(&admin, &(500 * USDC));
    assert_instance_ttl_extended(&env);

    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.set_member(&member, &String::from_str(&env, "Kid"), &(100 * USDC), &DAY);
    assert_instance_ttl_extended(&env);
    assert_member_ttl_extended(&env, &member);

    // withdraw MUST extend BOTH persistent member TTL and instance TTL
    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.withdraw(&member, &(20 * USDC));
    assert_instance_ttl_extended(&env);
    assert_member_ttl_extended(&env, &member);

    // release_bonus MUST extend BOTH
    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.release_bonus(&member, &(10 * USDC));
    assert_instance_ttl_extended(&env);
    assert_member_ttl_extended(&env, &member);

    // set_member_paused MUST extend BOTH
    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.set_member_paused(&member, &true);
    assert_instance_ttl_extended(&env);
    assert_member_ttl_extended(&env, &member);

    // update_cap MUST extend BOTH
    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.update_cap(&member, &(150 * USDC));
    assert_instance_ttl_extended(&env);
    assert_member_ttl_extended(&env, &member);

    // update_member_label MUST extend BOTH
    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.update_member_label(&member, &String::from_str(&env, "Updated"));
    assert_instance_ttl_extended(&env);
    assert_member_ttl_extended(&env, &member);

    // set_frozen MUST extend instance TTL
    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.set_frozen(&true);
    assert_instance_ttl_extended(&env);

    // admin_withdraw MUST extend instance TTL
    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.admin_withdraw(&(10 * USDC));
    assert_instance_ttl_extended(&env);

    // remove_member MUST extend instance TTL
    env.ledger().with_mut(|l| l.sequence_number += 160_000);
    client.remove_member(&member);
    assert_instance_ttl_extended(&env);
}

// ---------------------------------------------------------------------------
// 7. SEP-41 Token Failure Atomicity
// ---------------------------------------------------------------------------

#[test]
fn test_failed_token_transfer_does_not_corrupt_vault_state() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, admin, _tid, _token, _token_admin) = setup_vault(&env);

    // Admin has 0 balance; funding must fail and leave total_deposited == 0
    let res = client.try_fund(&admin, &(50 * USDC));
    assert!(res.is_err());
    assert_eq!(client.get_vault().total_deposited, 0);
    assert_eq!(client.vault_balance(), 0);
}

// ---------------------------------------------------------------------------
// 8. Event Emission Verification
// ---------------------------------------------------------------------------

#[test]
fn test_all_mutating_actions_emit_contract_events() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 5_000_000);

    let (client, _cid, admin, _tid, _token, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    let new_admin = Address::generate(&env);

    token_admin.mint(&admin, &(200 * USDC));

    let count_events = |env: &Env| env.events().all().events().len();

    client.fund(&admin, &(200 * USDC));
    assert!(count_events(&env) >= 1, "fund must emit VaultFunded");

    client.set_member(&member, &String::from_str(&env, "Utilities"), &(100 * USDC), &DAY);
    assert!(count_events(&env) >= 1, "set_member must emit MemberConfigured");

    client.release_bonus(&member, &(20 * USDC));
    assert!(count_events(&env) >= 1, "release_bonus must emit BonusReleased");

    client.withdraw(&member, &(30 * USDC));
    assert!(count_events(&env) >= 1, "withdraw must emit AllowanceWithdrawn");

    client.set_member_paused(&member, &true);
    assert!(count_events(&env) >= 1, "set_member_paused must emit MemberPauseChanged");

    client.update_cap(&member, &(120 * USDC));
    assert!(count_events(&env) >= 1, "update_cap must emit CapUpdated");

    client.update_member_label(&member, &String::from_str(&env, "Bills"));
    assert!(count_events(&env) >= 1, "update_member_label must emit MemberLabelUpdated");

    client.set_frozen(&true);
    assert!(count_events(&env) >= 1, "set_frozen must emit VaultFreezeChanged");

    client.admin_withdraw(&(50 * USDC));
    assert!(count_events(&env) >= 1, "admin_withdraw must emit AdminWithdrawn");

    client.remove_member(&member);
    assert!(count_events(&env) >= 1, "remove_member must emit MemberRemoved");

    client.transfer_admin(&new_admin);
    assert!(count_events(&env) >= 1, "transfer_admin must emit AdminTransferred");
}

// ---------------------------------------------------------------------------
// 9. Deterministic State-Machine Invariant Fuzz Test (200 steps)
// ---------------------------------------------------------------------------

#[test]
fn test_state_machine_financial_and_membership_invariants() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| {
        l.timestamp = 10_000_000;
        l.sequence_number = 1_000;
        l.max_entry_ttl = 500_000;
    });

    let (client, _cid, admin, _tid, token, token_admin) = setup_vault(&env);
    let members = [
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
    ];
    let mut active = [false; 4];

    let total_minted = 50_000 * USDC;
    token_admin.mint(&admin, &total_minted);
    client.fund(&admin, &(5_000 * USDC));

    let mut seed: u64 = 0x5EED_C0DE_1234_5678;
    let mut next_u64 = || -> u64 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        seed
    };

    for step in 0..200u32 {
        let op = next_u64() % 10;
        let idx = (next_u64() as usize) % 4;
        let m = &members[idx];

        match op {
            0 => {
                // Fund random amount from admin
                let amt = ((next_u64() % 200) as i128 + 1) * USDC;
                if token.balance(&admin) >= amt {
                    let _ = client.try_fund(&admin, &amt);
                }
            }
            1 => {
                // Add or update member
                let cap = ((next_u64() % 150) as i128 + 10) * USDC;
                let period = DAY + (next_u64() % (7 * DAY));
                let res = client.try_set_member(m, &String::from_str(&env, "M"), &cap, &period);
                assert!(res.is_ok());
                active[idx] = true;
            }
            2 | 3 => {
                // Member withdraw attempt (may legitimately fail due to frozen/paused/cap/balance)
                let amt = ((next_u64() % 120) as i128 + 1) * USDC;
                let _ = client.try_withdraw(m, &amt);
            }
            4 => {
                // Release bonus
                let bonus = ((next_u64() % 80) as i128 + 1) * USDC;
                let _ = client.try_release_bonus(m, &bonus);
            }
            5 => {
                // Admin withdraw
                let amt = ((next_u64() % 250) as i128 + 1) * USDC;
                let _ = client.try_admin_withdraw(&amt);
            }
            6 => {
                // Toggle member pause
                let paused = (next_u64() % 2) == 0;
                let _ = client.try_set_member_paused(m, &paused);
            }
            7 => {
                // Toggle vault freeze
                let frozen = (next_u64() % 5) == 0; // unfreeze more often so withdrawals happen
                client.set_frozen(&frozen);
            }
            8 => {
                // Remove member
                let res = client.try_remove_member(m);
                if active[idx] {
                    assert!(res.is_ok());
                    active[idx] = false;
                } else {
                    assert_eq!(res, Err(Ok(VaultError::MemberNotFound)));
                }
            }
            _ => {
                // Advance ledger time (up to 10 days) and update cap
                let dt = next_u64() % (10 * DAY);
                env.ledger().with_mut(|l| l.timestamp += dt);
                let new_cap = ((next_u64() % 180) as i128 + 5) * USDC;
                let _ = client.try_update_cap(m, &new_cap);
            }
        }

        // Assert ALL invariants after every single step
        let summary = client.get_summary();
        let cfg = client.get_vault();
        let vault_bal = client.vault_balance();

        // Invariant 1: Exact accounting reconciliation
        assert_eq!(
            vault_bal,
            cfg.total_deposited - cfg.total_withdrawn - cfg.total_admin_withdrawn,
            "step {step}: vault balance accounting mismatch"
        );

        // Invariant 2 & 3: Reserved bonuses equal sum of active member bonuses and <= vault balance
        let mut sum_bonuses: i128 = 0;
        let mut expected_active_count: u32 = 0;
        let list = client.list_members();
        for (i, addr) in members.iter().enumerate() {
            if active[i] {
                expected_active_count += 1;
                assert!(client.is_member(addr), "step {step}: active member missing");
                assert!(list.contains(addr), "step {step}: active member not in list");
                let rec = client.get_member(addr);
                sum_bonuses += rec.bonus_balance;
            } else {
                assert!(!client.is_member(addr), "step {step}: removed member still present");
                assert!(!list.contains(addr), "step {step}: removed member still in list");
                assert_eq!(
                    client.try_get_member(addr),
                    Err(Ok(VaultError::MemberNotFound))
                );
            }
        }
        assert_eq!(
            cfg.total_reserved_bonuses, sum_bonuses,
            "step {step}: reserved bonus sum mismatch"
        );
        assert_eq!(
            summary.available_for_admin_withdraw,
            (vault_bal - cfg.total_reserved_bonuses).max(0),
            "step {step}: available_for_admin_withdraw mismatch"
        );

        // Invariant 4: Membership count consistency
        assert_eq!(list.len(), expected_active_count);
        assert_eq!(client.member_count(), expected_active_count);
        assert_eq!(summary.member_count, expected_active_count);

        // Invariant 5: Strict conservation of tokens across all participants
        let total_held = vault_bal
            + token.balance(&admin)
            + token.balance(&members[0])
            + token.balance(&members[1])
            + token.balance(&members[2])
            + token.balance(&members[3]);
        assert_eq!(
            total_held, total_minted,
            "step {step}: token conservation violated"
        );
    }
}
