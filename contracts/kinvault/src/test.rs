#![cfg(test)]

use super::*;
use soroban_sdk::{
    map,
    testutils::{
        storage::Instance, storage::Persistent, Address as _, Events, IssuerFlags, Ledger,
        MockAuth, MockAuthInvoke,
    },
    token::{Client as TokenClient, StellarAssetClient},
    vec, Address, Env, IntoVal, Map, String, Symbol, Val,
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

    let contract_id = env.register(KinVaultContract, (&admin, &token_id));
    let client = KinVaultContractClient::new(env, &contract_id);

    (
        client,
        contract_id,
        admin,
        token_id,
        token_client,
        token_admin,
    )
}

// ---------------------------------------------------------------------------
// 1. Vault Lifecycle & Initialization
// ---------------------------------------------------------------------------

#[test]
fn test_atomic_constructor_initializes_vault_and_two_step_admin_handover() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, _cid, admin, token_id, _token, _token_admin) = setup_vault(&env);
    let cfg = client.get_vault();
    assert_eq!(cfg.admin, admin);
    assert_eq!(cfg.token, token_id);
    assert!(!cfg.frozen);
    assert_eq!(cfg.total_deposited, 0);
    assert_eq!(cfg.total_withdrawn, 0);
    assert_eq!(cfg.total_bonus_withdrawn, 0);
    assert_eq!(cfg.total_admin_withdrawn, 0);
    assert_eq!(cfg.total_reserved_bonuses, 0);
    assert_eq!(client.member_count(), 0);
    assert_eq!(client.get_pending_admin(), None);

    // Accepting or cancelling without a pending proposal fails cleanly
    assert_eq!(
        client.try_accept_admin(),
        Err(Ok(VaultError::NoPendingAdmin))
    );
    assert_eq!(
        client.try_cancel_admin_transfer(),
        Err(Ok(VaultError::NoPendingAdmin))
    );

    // Proposing current admin is rejected
    assert_eq!(
        client.try_propose_admin(&admin),
        Err(Ok(VaultError::InvalidAddress))
    );

    // Propose a candidate, verify old admin keeps authority, then cancel
    let first_candidate = Address::generate(&env);
    client.propose_admin(&first_candidate);
    assert_eq!(client.get_pending_admin(), Some(first_candidate));
    assert_eq!(client.get_vault().admin, admin);
    client.cancel_admin_transfer();
    assert_eq!(client.get_pending_admin(), None);

    // Propose a second candidate and accept
    let new_admin = Address::generate(&env);
    client.propose_admin(&new_admin);
    assert_eq!(client.get_pending_admin(), Some(new_admin.clone()));
    client.accept_admin();
    assert_eq!(client.get_vault().admin, new_admin);
    assert_eq!(client.get_pending_admin(), None);
}

#[test]
#[should_panic(expected = "Error(Contract, #12)")]
fn test_constructor_rejects_self_referential_token() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let cid = Address::generate(&env);
    env.register_at(&cid, KinVaultContract, (&admin, &cid));
}

#[test]
#[should_panic(expected = "Error(Contract, #12)")]
fn test_constructor_rejects_self_referential_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let cid = Address::generate(&env);
    env.register_at(&cid, KinVaultContract, (&cid, &sac.address()));
}

#[test]
fn test_fund_validations_and_third_party_contributions() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, admin, _tid, token, token_admin) = setup_vault(&env);
    let relative = Address::generate(&env);

    assert_eq!(
        client.try_fund(&admin, &0),
        Err(Ok(VaultError::InvalidAmount))
    );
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

    client.set_member(
        &m1,
        &String::from_str(&env, "Tuition"),
        &(100 * USDC),
        &WEEK,
    );
    client.set_member(
        &m2,
        &String::from_str(&env, "Groceries"),
        &(80 * USDC),
        &WEEK,
    );
    client.set_member(&m3, &String::from_str(&env, "Transit"), &(40 * USDC), &DAY);

    // Updating existing member must not duplicate list entry
    client.set_member(&m2, &String::from_str(&env, "Food"), &(90 * USDC), &WEEK);
    assert_eq!(client.member_count(), 3);
    assert_eq!(client.get_summary().member_count, 3);
    assert_eq!(client.list_members().len(), 3);

    client.release_bonus(&m2, &(25 * USDC));
    client.release_bonus(&m3, &(10 * USDC));
    client.withdraw(&m2, &(100 * USDC)); // 90 from the cap and 10 from the bonus
    client.set_member_paused(&m2, &true);
    assert_eq!(client.get_vault().total_reserved_bonuses, 25 * USDC);
    assert_eq!(client.available_for_admin_withdraw(), 375 * USDC);

    // Remove m2: persistent record AND MemberList must both be updated, and bonus released
    client.remove_member(&m2);
    assert!(!client.is_member(&m2));
    assert_eq!(
        client.try_get_member(&m2),
        Err(Ok(VaultError::MemberNotFound))
    );
    assert_eq!(client.member_count(), 2);
    assert_eq!(client.get_summary().member_count, 2);

    let list = client.list_members();
    assert_eq!(list.len(), 2);
    assert!(list.contains(&m1));
    assert!(!list.contains(&m2));
    assert!(list.contains(&m3));

    // Removal releases m2's remaining 15 and preserves m3's 10.
    let summary = client.get_summary();
    assert_eq!(summary.total_reserved_bonuses, 10 * USDC);
    assert_eq!(summary.available_for_admin_withdraw, 390 * USDC);
    assert_eq!(summary.total_deposited, 500 * USDC);
    assert_eq!(summary.total_withdrawn, 100 * USDC);
    assert_eq!(summary.total_bonus_withdrawn, 10 * USDC);

    // Removing again must fail with MemberNotFound
    assert_eq!(
        client.try_remove_member(&m2),
        Err(Ok(VaultError::MemberNotFound))
    );

    assert_eq!(client.get_summary(), summary);
    client.admin_withdraw(&(390 * USDC));
    assert_eq!(client.get_summary().total_admin_withdrawn, 390 * USDC);
    assert_eq!(client.vault_balance(), client.get_member(&m3).bonus_balance);

    // Re-adding m2 later starts a fresh allowance record
    env.ledger().with_mut(|l| l.timestamp = 1_050_000);
    client.set_member(
        &m2,
        &String::from_str(&env, "Rejoined"),
        &(60 * USDC),
        &WEEK,
    );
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
    assert_eq!(client.get_summary().total_bonus_withdrawn, 10 * USDC);
    assert_eq!(client.get_summary().total_withdrawn, 100 * USDC);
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
        client.try_set_member(
            &member,
            &String::from_str(&env, "Short"),
            &(10 * USDC),
            &3599
        ),
        Err(Ok(VaultError::InvalidPeriod))
    );

    token_admin.mint(&admin, &(300 * USDC));
    client.fund(&admin, &(300 * USDC));
    client.set_member(
        &member,
        &String::from_str(&env, "Books"),
        &(100 * USDC),
        &DAY,
    );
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
    client.set_member(
        &member,
        &String::from_str(&env, "Weekly"),
        &(100 * USDC),
        &WEEK,
    );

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
    env.ledger()
        .with_mut(|l| l.timestamp = 1_000_000 + WEEK - 1);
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
    // A giant release fails the liquidity check before resource totals are changed.
    let before = client.get_summary();
    assert_eq!(
        client.try_release_bonus(&member, &i128::MAX),
        Err(Ok(VaultError::InsufficientVaultBalance))
    );
    assert_eq!(client.get_summary(), before);

    // A withdrawal can make an oversized nominal allowance representable again.
    assert_eq!(client.withdraw(&member, &1), i128::MAX);

    // Seed a counter at its portable integer limit without an impractical number of transfers.
    let cid = client.address.clone();
    env.as_contract(&cid, || {
        let mut cfg = load_config(&env).unwrap();
        cfg.total_deposited = i128::MAX;
        cfg.total_withdrawn = i128::MAX;
        cfg.total_admin_withdrawn = i128::MAX;
        env.storage().instance().set(&DataKey::Config, &cfg);
    });
    token_admin.mint(&admin, &1);
    let before = client.get_summary();
    let member_before = client.get_member(&member);
    assert_eq!(
        client.try_fund(&admin, &1),
        Err(Ok(VaultError::ArithmeticOverflow))
    );
    assert_eq!(
        client.try_withdraw(&member, &1),
        Err(Ok(VaultError::ArithmeticOverflow))
    );
    assert_eq!(
        client.try_admin_withdraw(&1),
        Err(Ok(VaultError::ArithmeticOverflow))
    );
    assert_eq!(client.get_summary(), before);
    assert_eq!(client.get_member(&member), member_before);
}

#[test]
fn test_reservation_underflow_fails_atomically() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, cid, admin, _, _, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    token_admin.mint(&admin, &100);
    client.fund(&admin, &100);
    client.set_member(&member, &String::from_str(&env, "Kid"), &1, &DAY);
    client.release_bonus(&member, &40);

    // Simulate damaged accounting to exercise the guard against a negative reservation.
    env.as_contract(&cid, || {
        let mut cfg = load_config(&env).unwrap();
        cfg.total_reserved_bonuses = 5;
        env.storage().instance().set(&DataKey::Config, &cfg);
    });
    let before = client.get_summary();
    let member_before = client.get_member(&member);
    assert_eq!(
        client.try_remove_member(&member),
        Err(Ok(VaultError::ArithmeticUnderflow))
    );
    assert_eq!(
        client.try_withdraw(&member, &7),
        Err(Ok(VaultError::ArithmeticUnderflow))
    );
    assert_eq!(client.get_summary(), before);
    assert_eq!(client.get_member(&member), member_before);
    assert!(client.list_members().contains(&member));
}

#[test]
fn test_period_timestamp_limit_uses_elapsed_time() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = u64::MAX - DAY);
    let (client, _, admin, _, _, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    token_admin.mint(&admin, &4);
    client.fund(&admin, &4);
    client.set_member(&member, &String::from_str(&env, "Kid"), &2, &DAY);

    assert_eq!(client.next_reset_timestamp(&member), u64::MAX);
    client.withdraw(&member, &2);
    env.ledger().with_mut(|l| l.timestamp = u64::MAX - 1);
    assert_eq!(client.remaining_allowance(&member), 0);
    env.ledger().with_mut(|l| l.timestamp = u64::MAX);
    assert_eq!(client.withdraw(&member, &2), 0);
    assert_eq!(client.remaining_allowance(&member), 0);
    assert_eq!(
        client.try_next_reset_timestamp(&member),
        Err(Ok(VaultError::ArithmeticOverflow))
    );
    assert_eq!(
        client.try_withdraw(&member, &1),
        Err(Ok(VaultError::AllowanceExceeded))
    );
}

#[test]
fn test_vault_address_cannot_be_a_transfer_counterparty() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, cid, admin, _, _, token_admin) = setup_vault(&env);
    token_admin.mint(&admin, &10);
    client.fund(&admin, &10);
    let before = client.get_summary();
    assert_eq!(
        client.try_fund(&cid, &1),
        Err(Ok(VaultError::InvalidAddress))
    );
    assert_eq!(
        client.try_set_member(&cid, &String::from_str(&env, "Vault"), &1, &DAY),
        Err(Ok(VaultError::InvalidAddress))
    );
    assert_eq!(
        client.try_propose_admin(&cid),
        Err(Ok(VaultError::InvalidAddress))
    );
    assert_eq!(client.get_summary(), before);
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

    // Regular admin payout uses only unreserved funds, then a freeze blocks members.
    assert_eq!(client.admin_withdraw(&(20 * USDC)), 180 * USDC);
    client.set_frozen(&true);
    assert_eq!(
        client.try_withdraw(&m1, &1),
        Err(Ok(VaultError::VaultFrozen))
    );
    assert_eq!(
        client.try_admin_withdraw(&(80 * USDC + 1)),
        Err(Ok(VaultError::InsufficientUnreservedBalance))
    );
    assert_eq!(client.admin_withdraw(&(80 * USDC)), 100 * USDC);
    assert_eq!(token.balance(&admin), 100 * USDC);
    assert_eq!(client.get_vault().total_admin_withdrawn, 100 * USDC);
    assert_eq!(client.available_for_admin_withdraw(), 0);

    client.set_frozen(&false);
    let member_before = client.get_member(&m1);
    let summary_before = client.get_summary();
    // The live vault holds 100, but m1 can spend only its own 60.
    assert_eq!(
        client.try_withdraw(&m1, &(70 * USDC)),
        Err(Ok(VaultError::InsufficientUnreservedBalance))
    );
    assert_eq!(client.get_member(&m1), member_before);
    assert_eq!(client.get_summary(), summary_before);

    client.withdraw(&m1, &(60 * USDC));
    assert_eq!(client.get_member(&m1).withdrawn_in_period, 0);
    assert_eq!(client.get_member(&m1).bonus_balance, 0);
    let summary = client.get_summary();
    assert_eq!(summary.total_reserved_bonuses, 40 * USDC);
    assert_eq!(summary.current_balance, 40 * USDC);
    assert_eq!(summary.total_bonus_withdrawn, 60 * USDC);
    assert_eq!(
        client.try_withdraw(&m1, &1),
        Err(Ok(VaultError::InsufficientUnreservedBalance))
    );
    assert_eq!(
        client.try_admin_withdraw(&1),
        Err(Ok(VaultError::InsufficientUnreservedBalance))
    );
    client.withdraw(&m2, &(40 * USDC));
    assert_eq!(client.get_summary().total_bonus_withdrawn, 100 * USDC);
    assert_eq!(client.get_summary().total_reserved_bonuses, 0);
    assert_eq!(client.vault_balance(), 0);
}

// ---------------------------------------------------------------------------
// 5. Authorization Tests (Negative & Cross-Actor)
// ---------------------------------------------------------------------------

#[test]
fn test_constructor_binds_admin_and_token_atomically() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token_id = sac.address();
    let cid = env.register(KinVaultContract, (&admin, &token_id));
    let client = KinVaultContractClient::new(&env, &cid);
    let cfg = client.get_vault();
    assert_eq!(cfg.admin, admin);
    assert_eq!(cfg.token, token_id);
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
fn test_auth_failure_unauthorized_propose_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _cid, _admin, _tid, _token, _token_admin) = setup_vault(&env);
    let attacker = Address::generate(&env);
    env.set_auths(&[]);
    client.propose_admin(&attacker);
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_wrong_recipient_cannot_accept_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, cid, _admin, _tid, _token, _token_admin) = setup_vault(&env);
    let intended = Address::generate(&env);
    let attacker = Address::generate(&env);
    client.propose_admin(&intended);

    env.set_auths(&[]);
    client
        .mock_auths(&[MockAuth {
            address: &attacker,
            invoke: &MockAuthInvoke {
                contract: &cid,
                fn_name: "accept_admin",
                args: ().into_val(&env),
                sub_invokes: &[],
            },
        }])
        .accept_admin();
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

    client.propose_admin(&new_admin);
    assert_eq!(client.get_vault().admin, old_admin);
    client.accept_admin();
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
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_unfreeze() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _, _, _, _, _) = setup_vault(&env);
    client.set_frozen(&true);
    env.set_auths(&[]);
    client.set_frozen(&false);
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_auth_failure_unauthorized_unpause() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _, _, _, _, _) = setup_vault(&env);
    let member = Address::generate(&env);
    client.set_member(&member, &String::from_str(&env, "Kid"), &10, &DAY);
    client.set_member_paused(&member, &true);
    env.set_auths(&[]);
    client.set_member_paused(&member, &false);
}

#[test]
fn test_new_admin_succeeds_with_explicit_mock_auth() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, cid, _old_admin, _tid, _token, _token_admin) = setup_vault(&env);
    let new_admin = Address::generate(&env);

    client.propose_admin(&new_admin);
    client.accept_admin();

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

#[test]
fn test_member_payout_with_only_member_authorization() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, cid, admin, _, token, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    token_admin.mint(&admin, &50);
    client.fund(&admin, &50);
    client.set_member(&member, &String::from_str(&env, "Kid"), &100, &DAY);
    client.release_bonus(&member, &50);

    env.set_auths(&[]);
    let amount = 40_i128;
    assert_eq!(
        client
            .mock_auths(&[MockAuth {
                address: &member,
                invoke: &MockAuthInvoke {
                    contract: &cid,
                    fn_name: "withdraw",
                    args: (member.clone(), amount).into_val(&env),
                    sub_invokes: &[],
                },
            }])
            .withdraw(&member, &amount),
        110
    );
    assert_eq!(token.balance(&member), 40);
    assert_eq!(client.get_summary().total_bonus_withdrawn, 40);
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
            env.storage()
                .persistent()
                .get_ttl(&DataKey::Member(m.clone()))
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

#[test]
fn test_vault_activity_renews_idle_member_under_network_ttl_limit() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| {
        l.sequence_number = 1_000;
        l.max_entry_ttl = 100_001;
    });
    let (client, cid, admin, _, _, token_admin) = setup_vault(&env);
    let idle = Address::generate(&env);
    client.set_member(&idle, &String::from_str(&env, "Idle"), &100, &DAY);
    token_admin.mint(&admin, &100);
    client.fund(&admin, &100);
    client.release_bonus(&idle, &100);

    for _ in 0..3 {
        env.ledger().with_mut(|l| l.sequence_number += 60_000);
        let max_ttl = env.as_contract(&cid, || env.storage().max_ttl());
        let idle_ttl = || {
            env.as_contract(&cid, || {
                env.storage()
                    .persistent()
                    .get_ttl(&DataKey::Member(idle.clone()))
            })
        };

        let before = idle_ttl();
        assert!(before < max_ttl);
        assert_eq!(client.get_summary().total_reserved_bonuses, 100);
        assert_eq!(client.get_member(&idle).bonus_balance, 100);
        assert_eq!(idle_ttl(), before);
        // This touches only the vault configuration as part of its business logic.
        client.set_frozen(&true);
        assert_eq!(idle_ttl(), max_ttl);
        assert_eq!(
            env.as_contract(&cid, || env.storage().instance().get_ttl()),
            max_ttl
        );
    }

    client.set_frozen(&false);
    assert_eq!(client.withdraw(&idle, &100), 100);
    assert_eq!(client.get_summary().total_reserved_bonuses, 0);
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
    assert_eq!(
        client.try_fund(&admin, &(50 * USDC)),
        Err(Ok(VaultError::TokenTransferFailed))
    );
    assert_eq!(client.get_vault().total_deposited, 0);
    assert_eq!(client.vault_balance(), 0);
}

#[test]
fn test_failed_member_token_payout_preserves_pending_period_reset_and_bonus() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(admin.clone());
    sac.issuer().set_flag(IssuerFlags::RevocableFlag);
    let token = TokenClient::new(&env, &sac.address());
    let token_admin = StellarAssetClient::new(&env, &sac.address());
    let cid = env.register(KinVaultContract, (&admin, &sac.address()));
    let client = KinVaultContractClient::new(&env, &cid);
    let member = Address::generate(&env);
    token_admin.mint(&admin, &100);
    client.fund(&admin, &100);
    client.set_member(&member, &String::from_str(&env, "Kid"), &30, &DAY);
    client.release_bonus(&member, &25);
    client.withdraw(&member, &20);
    env.ledger().with_mut(|l| l.timestamp += DAY);
    let before = client.get_summary();
    let member_before = client.get_member(&member);
    token_admin.set_authorized(&member, &false);
    assert!(!token_admin.authorized(&member));

    assert_eq!(
        client.try_withdraw(&member, &40),
        Err(Ok(VaultError::TokenTransferFailed))
    );
    assert!(env
        .events()
        .all()
        .filter_by_contract(&cid)
        .events()
        .is_empty());
    assert_eq!(client.get_summary(), before);
    assert_eq!(client.get_member(&member), member_before);
    assert_eq!(token.balance(&member), 20);

    token_admin.set_authorized(&member, &true);
    assert_eq!(client.withdraw(&member, &40), 15);
    assert_eq!(client.get_summary().total_bonus_withdrawn, 10);
}

// ---------------------------------------------------------------------------
// 8. Event Emission Verification
// ---------------------------------------------------------------------------

#[test]
fn test_all_mutating_actions_emit_contract_events() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 5_000_000);

    let (client, cid, admin, tid, _, token_admin) = setup_vault(&env);
    let member = Address::generate(&env);
    let new_admin = Address::generate(&env);

    // Compare each invocation's events against independent wire expectations.
    let event = |name: &str, actor: &Address, data: Val| {
        let topics = vec![
            &env,
            Symbol::new(&env, name).into_val(&env),
            actor.into_val(&env),
        ];
        (cid.clone(), topics, data)
    };
    let assert_event = |name, actor, data| {
        assert_eq!(
            env.events().all().filter_by_contract(&cid),
            vec![&env, event(name, actor, data)]
        );
    };
    let money =
        |field: &str, amount: i128| map![&env, (Symbol::new(&env, field), amount)].into_val(&env);
    let flag =
        |field: &str, value: bool| map![&env, (Symbol::new(&env, field), value)].into_val(&env);
    let address = |field: &str, address: &Address| {
        map![&env, (Symbol::new(&env, field), address.clone())].into_val(&env)
    };

    assert_event("vault_initialized", &admin, address("token", &tid));
    token_admin.mint(&admin, &(200 * USDC));
    client.fund(&admin, &(200 * USDC));
    assert_event("vault_funded", &admin, money("amount", 200 * USDC));
    client.set_member(
        &member,
        &String::from_str(&env, "Utilities"),
        &(100 * USDC),
        &DAY,
    );
    assert_event(
        "member_configured",
        &member,
        Map::<Symbol, Val>::from_array(
            &env,
            [
                (
                    Symbol::new(&env, "cap_per_period"),
                    (100 * USDC).into_val(&env),
                ),
                (Symbol::new(&env, "period_seconds"), DAY.into_val(&env)),
            ],
        )
        .into_val(&env),
    );
    client.release_bonus(&member, &(20 * USDC));
    assert_event("bonus_released", &member, money("bonus", 20 * USDC));
    client.withdraw(&member, &(110 * USDC));
    assert_eq!(
        env.events().all().filter_by_contract(&cid),
        vec![
            &env,
            event("allowance_withdrawn", &member, money("amount", 110 * USDC)),
            event("bonus_withdrawn", &member, money("amount", 10 * USDC)),
        ]
    );
    client.set_member_paused(&member, &true);
    assert_event("member_pause_changed", &member, flag("paused", true));
    client.set_member_paused(&member, &false);
    assert_event("member_pause_changed", &member, flag("paused", false));
    client.update_cap(&member, &(120 * USDC));
    assert_event("cap_updated", &member, money("new_cap", 120 * USDC));
    client.update_member_label(&member, &String::from_str(&env, "Bills"));
    assert_event("member_label_updated", &member, address("admin", &admin));
    client.set_frozen(&true);
    assert_event("vault_freeze_changed", &admin, flag("frozen", true));
    client.admin_withdraw(&(50 * USDC));
    assert_event("admin_withdrawn", &admin, money("amount", 50 * USDC));
    client.remove_member(&member);
    assert_event(
        "member_removed",
        &member,
        money("released_bonus", 10 * USDC),
    );
    client.set_frozen(&false);
    assert_event("vault_freeze_changed", &admin, flag("frozen", false));
    client.propose_admin(&new_admin);
    assert_event(
        "admin_transfer_proposed",
        &admin,
        address("pending_admin", &new_admin),
    );
    client.cancel_admin_transfer();
    assert_event(
        "admin_transfer_cancelled",
        &admin,
        address("cancelled_admin", &new_admin),
    );
    client.propose_admin(&new_admin);
    assert_event(
        "admin_transfer_proposed",
        &admin,
        address("pending_admin", &new_admin),
    );
    client.accept_admin();
    assert_event(
        "admin_transferred",
        &admin,
        address("new_admin", &new_admin),
    );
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
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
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

        assert!(cfg.total_reserved_bonuses >= 0);
        assert!(cfg.total_reserved_bonuses <= vault_bal);
        assert!((0..=cfg.total_withdrawn).contains(&cfg.total_bonus_withdrawn));
        assert_eq!(summary.total_bonus_withdrawn, cfg.total_bonus_withdrawn);

        // Invariant 2 & 3: Reserved bonuses equal sum of active member bonuses and <= vault balance
        let mut sum_bonuses: i128 = 0;
        let mut expected_active_count: u32 = 0;
        let list = client.list_members();
        for (i, addr) in members.iter().enumerate() {
            if active[i] {
                expected_active_count += 1;
                assert!(client.is_member(addr), "step {step}: active member missing");
                assert!(
                    list.contains(addr),
                    "step {step}: active member not in list"
                );
                let rec = client.get_member(addr);
                sum_bonuses += rec.bonus_balance;
            } else {
                assert!(
                    !client.is_member(addr),
                    "step {step}: removed member still present"
                );
                assert!(
                    !list.contains(addr),
                    "step {step}: removed member still in list"
                );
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
            vault_bal - cfg.total_reserved_bonuses,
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
