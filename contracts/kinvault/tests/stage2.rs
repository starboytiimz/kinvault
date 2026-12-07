use kinvault::{
    errors::VaultError, types::DataKey, KinVaultContract, KinVaultContractClient,
    MIN_PERIOD_SECONDS, TTL_EXTEND_TO,
};
use soroban_sdk::{
    testutils::{
        storage::Persistent, Address as _, Deployer, EnvTestConfig, Events, IssuerFlags, Ledger,
        MockAuth, MockAuthInvoke,
    },
    token::{Client as TokenClient, StellarAssetClient},
    xdr::{LedgerKey, ScVal},
    Address, Env, IntoVal, String, Symbol, TryIntoVal, Val,
};

const MEMBER_COUNT: usize = 3;
const INITIAL_TOKENS: i128 = 300;
const SEEDS: [u64; 4] = [0x7543_cd10, 0xaf6e_61d4, 0x5227_15e3, 0x9911_4da7];
const STEPS: usize = 180;

#[derive(Clone, Copy, Debug)]
enum Action {
    Fund(i128),
    Configure(usize, i128, u64),
    Remove(usize),
    Pause(usize, bool),
    Freeze(bool),
    Bonus(usize, i128),
    Withdraw(usize, i128),
    Recover(i128),
    Cap(usize, i128),
    Advance(u64),
}

#[derive(Clone, Copy, Default)]
struct Member {
    cap: i128,
    start: u64,
    period: u64,
    spent: i128,
    bonus: i128,
    paused: bool,
}

impl Member {
    fn remaining(self, now: u64) -> i128 {
        if now >= self.start + self.period {
            self.cap
        } else {
            (self.cap - self.spent).max(0)
        }
    }
}

struct Model {
    admin: i128,
    funded: i128,
    paid: [i128; MEMBER_COUNT],
    paid_bonus: i128,
    recovered: i128,
    now: u64,
    members: [Option<Member>; MEMBER_COUNT],
    frozen: bool,
}

impl Model {
    fn balance(&self) -> i128 {
        INITIAL_TOKENS - self.admin - self.paid.iter().sum::<i128>()
    }

    fn reserved(&self) -> i128 {
        self.members.iter().flatten().map(|m| m.bonus).sum()
    }

    fn apply(&mut self, action: Action) -> Result<i128, VaultError> {
        use VaultError::*;
        let balance = self.balance();
        let free = balance - self.reserved();
        match action {
            Action::Fund(amount) => {
                assert!(amount > 0 && amount <= self.admin);
                self.admin -= amount;
                self.funded += amount;
                Ok(self.balance())
            }
            Action::Configure(index, cap, period) => {
                let member = self.members[index].get_or_insert(Member {
                    start: self.now,
                    ..Member::default()
                });
                member.cap = cap;
                member.period = period;
                Ok(0)
            }
            Action::Remove(index) => {
                self.members[index].take().ok_or(MemberNotFound)?;
                Ok(0)
            }
            Action::Pause(index, paused) => {
                self.members[index].as_mut().ok_or(MemberNotFound)?.paused = paused;
                Ok(0)
            }
            Action::Freeze(frozen) => {
                self.frozen = frozen;
                Ok(0)
            }
            Action::Bonus(index, amount) => {
                let member = self.members[index].as_mut().ok_or(MemberNotFound)?;
                if amount > free {
                    return Err(InsufficientVaultBalance);
                }
                member.bonus += amount;
                Ok(member.bonus)
            }
            Action::Withdraw(index, amount) => {
                if self.frozen {
                    return Err(VaultFrozen);
                }
                let member = self.members[index].as_mut().ok_or(MemberNotFound)?;
                if member.paused {
                    return Err(MemberPaused);
                }
                let remaining = member.remaining(self.now);
                if amount > remaining + member.bonus {
                    return Err(AllowanceExceeded);
                }
                if amount > balance {
                    return Err(InsufficientVaultBalance);
                }
                let regular_budget = remaining.min(free);
                if amount > regular_budget + member.bonus {
                    return Err(InsufficientUnreservedBalance);
                }

                if self.now >= member.start + member.period {
                    member.start = self.now;
                    member.spent = 0;
                }
                let regular = regular_budget.min(amount);
                let bonus = amount - regular;
                member.spent += regular;
                member.bonus -= bonus;
                self.paid[index] += amount;
                self.paid_bonus += bonus;
                Ok(member.remaining(self.now) + member.bonus)
            }
            Action::Recover(amount) => {
                if amount > balance {
                    return Err(InsufficientVaultBalance);
                }
                if amount > free {
                    return Err(InsufficientUnreservedBalance);
                }
                self.admin += amount;
                self.recovered += amount;
                Ok(self.balance())
            }
            Action::Cap(index, cap) => {
                self.members[index].as_mut().ok_or(MemberNotFound)?.cap = cap;
                Ok(0)
            }
            Action::Advance(seconds) => {
                self.now += seconds;
                Ok(0)
            }
        }
    }
}

fn new_env() -> Env {
    Env::new_with_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    })
}

fn asset(env: &Env, admin: &Address) -> Address {
    let asset = env.register_stellar_asset_contract_v2(admin.clone());
    asset.issuer().set_flag(IssuerFlags::RevocableFlag);
    asset.issuer().set_flag(IssuerFlags::ClawbackEnabledFlag);
    asset.address()
}

fn run_model(wasm: Option<&[u8]>) {
    for original_seed in SEEDS {
        let env = new_env();
        env.ledger().with_mut(|ledger| ledger.timestamp = 10_000);
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let token_id = asset(&env, &admin);
        let token = TokenClient::new(&env, &token_id);
        let cid = match wasm {
            Some(wasm) => env.register(wasm, (&admin, &token_id)),
            None => env.register(KinVaultContract, (&admin, &token_id)),
        };
        let vault = KinVaultContractClient::new(&env, &cid);
        StellarAssetClient::new(&env, &token_id).mint(&admin, &INITIAL_TOKENS);
        let members: [Address; MEMBER_COUNT] = std::array::from_fn(|_| Address::generate(&env));
        let label = String::from_str(&env, "Member");
        let mut model = Model {
            admin: INITIAL_TOKENS,
            funded: 0,
            paid: [0; MEMBER_COUNT],
            paid_bonus: 0,
            recovered: 0,
            now: env.ledger().timestamp(),
            members: [None; MEMBER_COUNT],
            frozen: false,
        };

        let mut seed = original_seed;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        // Start each seed with overlapping allowances, other-member backing,
        // both withdrawal portions, and exact period-boundary spending.
        let setup = [
            Action::Fund(120),
            Action::Configure(0, 50, MIN_PERIOD_SECONDS),
            Action::Configure(1, 150, MIN_PERIOD_SECONDS),
            Action::Bonus(0, 30),
            Action::Bonus(1, 65),
            Action::Withdraw(0, 56),
            Action::Withdraw(0, 30),
            Action::Freeze(true),
            Action::Recover(1),
            Action::Freeze(false),
            Action::Advance(MIN_PERIOD_SECONDS - 1),
            Action::Withdraw(1, 5),
            Action::Advance(1),
            Action::Withdraw(1, 5),
            Action::Pause(0, true),
            Action::Remove(0),
            Action::Configure(0, 50, MIN_PERIOD_SECONDS),
        ];
        for step in 0..STEPS {
            env.cost_estimate().budget().reset_default();
            let action = if let Some(action) = setup.get(step) {
                *action
            } else {
                let index = (next() % MEMBER_COUNT as u64) as usize;
                let amount = i128::from(next() % 145 + 1);
                let period = MIN_PERIOD_SECONDS + next() % 3;
                match next() % 12 {
                    0 if model.admin > 0 => Action::Fund(amount.min(model.admin)),
                    1 => Action::Configure(index, amount, period),
                    2 => Action::Remove(index),
                    3 => Action::Pause(index, next() % 2 == 0),
                    4 => Action::Freeze(next() % 4 == 0),
                    5 | 6 => Action::Bonus(index, amount),
                    7 | 8 => Action::Withdraw(index, amount),
                    9 => Action::Recover(amount),
                    10 => Action::Cap(index, amount),
                    _ => Action::Advance(period),
                }
            };

            let expected = model.apply(action).map_err(Ok);
            let actual = match action {
                Action::Fund(amount) => vault.try_fund(&admin, &amount).map(Result::unwrap),
                Action::Configure(i, cap, period) => vault
                    .try_set_member(&members[i], &label, &cap, &period)
                    .map(|r| {
                        r.unwrap();
                        0
                    }),
                Action::Remove(i) => vault.try_remove_member(&members[i]).map(|r| {
                    r.unwrap();
                    0
                }),
                Action::Pause(i, paused) => {
                    vault.try_set_member_paused(&members[i], &paused).map(|r| {
                        r.unwrap();
                        0
                    })
                }
                Action::Freeze(frozen) => vault.try_set_frozen(&frozen).map(|r| {
                    r.unwrap();
                    0
                }),
                Action::Bonus(i, amount) => vault
                    .try_release_bonus(&members[i], &amount)
                    .map(Result::unwrap),
                Action::Withdraw(i, amount) => {
                    vault.try_withdraw(&members[i], &amount).map(Result::unwrap)
                }
                Action::Recover(amount) => vault.try_admin_withdraw(&amount).map(Result::unwrap),
                Action::Cap(i, cap) => vault.try_update_cap(&members[i], &cap).map(|r| {
                    r.unwrap();
                    0
                }),
                Action::Advance(seconds) => {
                    env.ledger().with_mut(|ledger| ledger.timestamp += seconds);
                    Ok(0)
                }
            };
            let context = format!("seed {original_seed:#x}, step {step}, {action:?}");
            assert_eq!(actual, expected, "{context}");
            if expected.is_err() {
                assert!(env.events().all().events().is_empty(), "{context}");
            }

            let summary = vault.get_summary();
            let balance = model.balance();
            let reserved = model.reserved();
            assert!((0..=balance).contains(&reserved), "{context}");
            assert_eq!(summary.current_balance, balance, "{context}");
            assert_eq!(summary.total_reserved_bonuses, reserved, "{context}");
            assert_eq!(
                summary.available_for_admin_withdraw,
                balance - reserved,
                "{context}"
            );
            assert_eq!(summary.total_deposited, model.funded, "{context}");
            assert_eq!(
                summary.total_withdrawn,
                model.paid.iter().sum::<i128>(),
                "{context}"
            );
            assert_eq!(summary.total_bonus_withdrawn, model.paid_bonus, "{context}");
            assert_eq!(summary.total_admin_withdrawn, model.recovered, "{context}");
            assert_eq!(summary.frozen, model.frozen, "{context}");
            assert_eq!(token.balance(&cid), balance, "{context}");
            assert_eq!(token.balance(&admin), model.admin, "{context}");
            let count = model.members.iter().flatten().count() as u32;
            let listed = vault.list_members();
            assert_eq!(listed.len(), count, "{context}");
            assert_eq!(summary.member_count, count, "{context}");
            assert_eq!(vault.member_count(), count, "{context}");
            for (i, address) in members.iter().enumerate() {
                assert_eq!(
                    token.balance(address),
                    model.paid[i],
                    "{context}, member {i}"
                );
                assert_eq!(
                    listed.contains(address),
                    model.members[i].is_some(),
                    "{context}, member {i}"
                );
                assert_eq!(
                    vault.is_member(address),
                    model.members[i].is_some(),
                    "{context}, member {i}"
                );
                if let Some(member) = model.members[i] {
                    let state = vault.get_member(address);
                    assert_eq!(
                        (
                            state.member,
                            state.label,
                            state.cap_per_period,
                            state.period_start,
                            state.period_seconds,
                            state.withdrawn_in_period,
                            state.bonus_balance,
                            state.paused
                        ),
                        (
                            address.clone(),
                            label.clone(),
                            member.cap,
                            member.start,
                            member.period,
                            member.spent,
                            member.bonus,
                            member.paused
                        ),
                        "{context}, member {i}"
                    );
                    assert_eq!(
                        vault.remaining_allowance(address),
                        member.remaining(model.now) + member.bonus,
                        "{context}, member {i}"
                    );
                    assert_eq!(
                        vault.next_reset_timestamp(address),
                        member.start + member.period,
                        "{context}, member {i}"
                    );
                } else {
                    assert_eq!(
                        vault.try_get_member(address),
                        Err(Ok(VaultError::MemberNotFound)),
                        "{context}, member {i}"
                    );
                }
            }
        }
    }
}

fn release_wasm() -> Vec<u8> {
    let path = std::env::var_os("KINVAULT_RELEASE_WASM").expect(
        "set KINVAULT_RELEASE_WASM to the optimized artifact produced by stellar contract build",
    );
    std::fs::read(path).expect("read the KinVault release WASM")
}

#[test]
fn financial_state_matches_model_native() {
    run_model(None);
}

#[test]
#[ignore = "requires a Stellar CLI release artifact via KINVAULT_RELEASE_WASM"]
fn financial_state_matches_model_release_wasm() {
    run_model(Some(&release_wasm()));
}

#[test]
#[ignore = "requires a Stellar CLI release artifact via KINVAULT_RELEASE_WASM"]
fn release_wasm_flagship_reconciles_two_members_and_bonus_payout() {
    const UNIT: i128 = 10_000_000;
    let env = new_env();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let first = Address::generate(&env);
    let second = Address::generate(&env);
    let token_id = asset(&env, &admin);
    let token = TokenClient::new(&env, &token_id);
    let cid = env.register(release_wasm().as_slice(), (&admin, &token_id));
    let vault = KinVaultContractClient::new(&env, &cid);
    StellarAssetClient::new(&env, &token_id).mint(&admin, &(100 * UNIT));
    assert_eq!(vault.fund(&admin, &(100 * UNIT)), 100 * UNIT);
    vault.set_member(
        &first,
        &String::from_str(&env, "First"),
        &(110 * UNIT),
        &MIN_PERIOD_SECONDS,
    );
    vault.set_member(
        &second,
        &String::from_str(&env, "Second"),
        &(10 * UNIT),
        &MIN_PERIOD_SECONDS,
    );
    assert_eq!(vault.remaining_allowance(&first), 110 * UNIT);
    assert_eq!(vault.remaining_allowance(&second), 10 * UNIT);

    let snapshot = |label: &str| {
        let summary = vault.get_summary();
        let first_state = vault.get_member(&first);
        let second_state = vault.get_member(&second);
        let balances = [
            token.balance(&cid),
            token.balance(&admin),
            token.balance(&first),
            token.balance(&second),
        ];
        assert_eq!(summary.current_balance, balances[0]);
        assert_eq!(
            summary.total_deposited,
            balances[0] + summary.total_withdrawn + summary.total_admin_withdrawn
        );
        assert_eq!(balances[1..].iter().sum::<i128>() + balances[0], 100 * UNIT);
        assert_eq!(
            summary.total_reserved_bonuses,
            first_state.bonus_balance + second_state.bonus_balance
        );
        println!(
            "{label}: balances [vault, admin, first, second]={balances:?}, funded={}, member_paid={}, bonus_paid={}, admin_paid={}, reserved={}, period_spent=[{}, {}]",
            summary.total_deposited,
            summary.total_withdrawn,
            summary.total_bonus_withdrawn,
            summary.total_admin_withdrawn,
            summary.total_reserved_bonuses,
            first_state.withdrawn_in_period,
            second_state.withdrawn_in_period
        );
        (summary, first_state, second_state, balances)
    };

    snapshot("funded");
    assert_eq!(vault.withdraw(&first, &(60 * UNIT)), 50 * UNIT);
    assert_eq!(vault.withdraw(&second, &(10 * UNIT)), 0);
    let before = snapshot("two member withdrawals");
    assert_eq!(
        vault.try_withdraw(&first, &(51 * UNIT)),
        Err(Ok(VaultError::AllowanceExceeded))
    );
    assert_eq!(snapshot("over-limit rejection"), before);
    assert_eq!(
        vault.try_withdraw(&first, &(40 * UNIT)),
        Err(Ok(VaultError::InsufficientVaultBalance))
    );
    assert_eq!(snapshot("liquidity rejection"), before);

    vault.release_bonus(&second, &(25 * UNIT));
    let reserved = snapshot("bonus reserved");
    assert_eq!(reserved.0.total_reserved_bonuses, 25 * UNIT);
    assert_eq!(
        vault.try_admin_withdraw(&(6 * UNIT)),
        Err(Ok(VaultError::InsufficientUnreservedBalance))
    );
    assert_eq!(snapshot("admin rejection"), reserved);
    vault.set_frozen(&true);
    assert_eq!(vault.admin_withdraw(&(5 * UNIT)), 25 * UNIT);
    vault.set_frozen(&false);
    assert_eq!(
        snapshot("before bonus payout").3,
        [25, 5, 60, 10].map(|n| n * UNIT)
    );

    env.set_auths(&[]);
    let payout = MockAuth {
        address: &second,
        invoke: &MockAuthInvoke {
            contract: &cid,
            fn_name: "withdraw",
            args: (second.clone(), 25 * UNIT).into_val(&env),
            sub_invokes: &[],
        },
    };
    assert_eq!(
        vault
            .mock_auths(std::slice::from_ref(&payout))
            .withdraw(&second, &(25 * UNIT)),
        0
    );
    let paid = snapshot("bonus paid");
    assert_eq!(paid.0.total_withdrawn, 95 * UNIT);
    assert_eq!(paid.0.total_bonus_withdrawn, 25 * UNIT);
    assert_eq!(paid.0.total_admin_withdrawn, 5 * UNIT);
    assert_eq!(paid.0.total_reserved_bonuses, 0);
    assert_eq!(paid.2.bonus_balance, 0);
    assert_eq!(paid.3, [0, 5, 60, 35].map(|n| n * UNIT));
    assert_eq!(
        vault
            .mock_auths(&[payout])
            .try_withdraw(&second, &(25 * UNIT)),
        Err(Ok(VaultError::AllowanceExceeded))
    );
    assert_eq!(snapshot("duplicate payout rejection"), paid);
}

#[test]
#[ignore = "requires a Stellar CLI release artifact via KINVAULT_RELEASE_WASM"]
fn release_wasm_restores_expired_vault_and_member_in_recording_host() {
    let env = new_env();
    env.ledger().with_mut(|ledger| {
        ledger.sequence_number = 1_000;
        ledger.timestamp = 1_000;
        ledger.max_entry_ttl = 500_000;
    });
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let member = Address::generate(&env);
    let token_id = asset(&env, &admin);
    let cid = env.register(release_wasm().as_slice(), (&admin, &token_id));
    let vault = KinVaultContractClient::new(&env, &cid);
    StellarAssetClient::new(&env, &token_id).mint(&admin, &100);
    vault.fund(&admin, &100);
    vault.set_member(
        &member,
        &String::from_str(&env, "Idle"),
        &50,
        &MIN_PERIOD_SECONDS,
    );
    vault.release_bonus(&member, &70);
    let member_key = DataKey::Member(member.clone());
    let member_ttl = || env.as_contract(&cid, || env.storage().persistent().get_ttl(&member_key));
    assert_eq!(member_ttl(), TTL_EXTEND_TO);

    let live_until = env.ledger().sequence() + TTL_EXTEND_TO;
    env.ledger().with_mut(|ledger| {
        ledger.sequence_number = live_until;
        ledger.timestamp += MIN_PERIOD_SECONDS;
    });
    assert_eq!(vault.get_member(&member).bonus_balance, 70);
    assert_eq!(member_ttl(), 0);

    env.ledger().with_mut(|ledger| ledger.sequence_number += 1);
    let vault_value: Val = cid.into_val(&env);
    let ScVal::Address(vault_address) = vault_value.try_into_val(&env).unwrap() else {
        panic!("vault identifier is not an XDR address");
    };
    let key_value: Val = member_key.clone().into_val(&env);
    let member_key_xdr: ScVal = key_value.try_into_val(&env).unwrap();
    let expired = env.to_ledger_snapshot();
    let mut expired_entries = 0;
    for (key, (_, ttl)) in expired.ledger_entries {
        let is_vault_entry = match key.as_ref() {
            LedgerKey::ContractData(data) => {
                data.contract == vault_address
                    && (data.key == member_key_xdr || data.key == ScVal::LedgerKeyContractInstance)
            }
            LedgerKey::ContractCode(_) => true, // KinVault is the only WASM in this fixture.
            _ => false,
        };
        if is_vault_entry {
            assert_eq!(ttl, Some(live_until));
            expired_entries += 1;
        }
    }
    assert_eq!(expired_entries, 3);

    // The SDK host's recording mode restores persistent entries as this read accesses them.
    assert_eq!(vault.get_member(&member).bonus_balance, 70);
    assert!(env.deployer().get_contract_instance_ttl(&cid) > 0);
    assert!(env.deployer().get_contract_code_ttl(&cid) > 0);
    assert!(member_ttl() > 0);
    assert_eq!(vault.get_summary().total_reserved_bonuses, 70);
    assert_eq!(vault.withdraw(&member, &50), 70);
    assert_eq!(vault.get_summary().total_bonus_withdrawn, 20);
    assert_eq!(vault.get_summary().total_reserved_bonuses, 50);
    vault.remove_member(&member);
    assert_eq!(vault.get_summary().available_for_admin_withdraw, 50);
    assert_eq!(
        vault.try_remove_member(&member),
        Err(Ok(VaultError::MemberNotFound))
    );
}

#[test]
#[ignore = "requires a Stellar CLI release artifact via KINVAULT_RELEASE_WASM"]
fn release_wasm_enforces_scoped_member_and_admin_authorization() {
    let env = new_env();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let member = Address::generate(&env);
    let token_id = asset(&env, &admin);
    let token = TokenClient::new(&env, &token_id);
    let cid = env.register(release_wasm().as_slice(), (&admin, &token_id));
    let vault = KinVaultContractClient::new(&env, &cid);
    StellarAssetClient::new(&env, &token_id).mint(&admin, &100);
    vault.fund(&admin, &100);
    vault.set_member(
        &member,
        &String::from_str(&env, "Member"),
        &50,
        &MIN_PERIOD_SECONDS,
    );
    vault.release_bonus(&member, &80);
    env.set_auths(&[]);

    let before = vault.get_summary();
    assert_eq!(
        vault
            .mock_auths(&[MockAuth {
                address: &member,
                invoke: &MockAuthInvoke {
                    contract: &cid,
                    fn_name: "admin_withdraw",
                    args: (20_i128,).into_val(&env),
                    sub_invokes: &[],
                },
            }])
            .try_admin_withdraw(&20),
        Err(Err(soroban_sdk::InvokeError::Abort))
    );
    assert!(env.events().all().events().is_empty());
    assert_eq!(vault.get_summary(), before);
    assert_eq!(
        vault
            .mock_auths(&[MockAuth {
                address: &admin,
                invoke: &MockAuthInvoke {
                    contract: &cid,
                    fn_name: "withdraw",
                    args: (member.clone(), 50_i128).into_val(&env),
                    sub_invokes: &[],
                },
            }])
            .try_withdraw(&member, &50),
        Err(Err(soroban_sdk::InvokeError::Abort))
    );
    assert!(env.events().all().events().is_empty());
    assert_eq!(vault.get_summary(), before);
    assert_eq!(
        vault
            .mock_auths(&[MockAuth {
                address: &member,
                invoke: &MockAuthInvoke {
                    contract: &cid,
                    fn_name: "withdraw",
                    args: (member.clone(), 50_i128).into_val(&env),
                    sub_invokes: &[],
                },
            }])
            .withdraw(&member, &50),
        80
    );
    assert_eq!(token.balance(&member), 50);
    assert_eq!(vault.get_summary().total_bonus_withdrawn, 30);
}

#[test]
#[ignore = "requires a Stellar CLI release artifact via KINVAULT_RELEASE_WASM"]
fn release_wasm_rejects_token_failures_and_reconciles_external_balance_changes() {
    let env = new_env();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let member = Address::generate(&env);
    let token_id = asset(&env, &admin);
    let token_admin = StellarAssetClient::new(&env, &token_id);
    let token = TokenClient::new(&env, &token_id);
    let cid = env.register(release_wasm().as_slice(), (&admin, &token_id));
    let vault = KinVaultContractClient::new(&env, &cid);
    token_admin.mint(&admin, &150);
    vault.fund(&admin, &100);
    vault.set_member(
        &member,
        &String::from_str(&env, "Member"),
        &35,
        &MIN_PERIOD_SECONDS,
    );
    vault.withdraw(&member, &20);
    vault.release_bonus(&member, &70);
    env.ledger()
        .with_mut(|ledger| ledger.timestamp += MIN_PERIOD_SECONDS);
    token_admin.set_authorized(&member, &false);
    let before = env.to_ledger_snapshot();
    assert_eq!(
        vault.try_withdraw(&member, &40),
        Err(Ok(VaultError::TokenTransferFailed))
    );
    assert!(env.events().all().events().is_empty());
    assert_eq!(env.to_ledger_snapshot(), before);

    token_admin.set_authorized(&member, &true);
    token_admin.clawback(&cid, &30);
    assert_eq!(vault.vault_balance(), 50);
    assert_eq!(
        vault.try_get_summary(),
        Err(Ok(VaultError::ArithmeticUnderflow))
    );
    let before = env.to_ledger_snapshot();
    assert_eq!(
        vault.try_admin_withdraw(&1),
        Err(Ok(VaultError::ArithmeticUnderflow))
    );
    assert_eq!(
        vault.try_release_bonus(&member, &1),
        Err(Ok(VaultError::ArithmeticUnderflow))
    );
    assert_eq!(
        vault.try_withdraw(&member, &1),
        Err(Ok(VaultError::ArithmeticUnderflow))
    );
    assert!(env.events().all().events().is_empty());
    assert_eq!(env.to_ledger_snapshot(), before);

    token.transfer(&admin, &cid, &20);
    let summary = vault.get_summary();
    assert_eq!(
        (
            summary.current_balance,
            summary.total_deposited,
            summary.total_reserved_bonuses
        ),
        (70, 100, 70)
    );
    assert_eq!(vault.withdraw(&member, &40), 65);
    assert_eq!(vault.get_summary().total_bonus_withdrawn, 40);
    assert_eq!(vault.get_summary().total_reserved_bonuses, 30);

    token.transfer(&admin, &cid, &5);
    token_admin.set_authorized(&admin, &false);
    let before = env.to_ledger_snapshot();
    assert_eq!(
        vault.try_admin_withdraw(&5),
        Err(Ok(VaultError::TokenTransferFailed))
    );
    assert!(env.events().all().events().is_empty());
    assert_eq!(
        vault.try_fund(&admin, &5),
        Err(Ok(VaultError::TokenTransferFailed))
    );
    assert!(env.events().all().events().is_empty());
    assert_eq!(env.to_ledger_snapshot(), before);
}

#[test]
#[ignore = "requires a Stellar CLI release artifact via KINVAULT_RELEASE_WASM"]
fn release_wasm_enforces_atomic_constructor_and_two_step_admin_handover() {
    let env = new_env();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let first_candidate = Address::generate(&env);
    let new_admin = Address::generate(&env);
    let bystander = Address::generate(&env);
    let token_id = asset(&env, &admin);
    let cid = env.register(release_wasm().as_slice(), (&admin, &token_id));
    let vault = KinVaultContractClient::new(&env, &cid);

    // Configuration is live immediately upon deployment with no uninitialized window
    assert_eq!(vault.get_vault().admin, admin);
    assert_eq!(vault.get_vault().token, token_id);
    assert_eq!(vault.get_pending_admin(), None);

    // Reinitialization is impossible: neither legacy `init` nor `__constructor` can be called post-deploy
    let init_args = soroban_sdk::vec![&env, bystander.into_val(&env), token_id.into_val(&env)];
    assert!(env
        .try_invoke_contract::<Val, soroban_sdk::InvokeError>(
            &cid,
            &Symbol::new(&env, "init"),
            init_args.clone(),
        )
        .is_err());
    assert!(env
        .try_invoke_contract::<Val, soroban_sdk::InvokeError>(
            &cid,
            &Symbol::new(&env, "__constructor"),
            init_args,
        )
        .is_err());
    assert_eq!(vault.get_vault().admin, admin);

    // Pending handover cancellation: propose, cancel, verify NoPendingAdmin
    vault.propose_admin(&first_candidate);
    assert_eq!(vault.get_pending_admin(), Some(first_candidate.clone()));
    vault.cancel_admin_transfer();
    assert_eq!(vault.get_pending_admin(), None);
    assert_eq!(
        vault.try_accept_admin(),
        Err(Ok(VaultError::NoPendingAdmin))
    );

    // Pending handover overwrite: propose first_candidate, overwrite with new_admin
    vault.propose_admin(&first_candidate);
    assert_eq!(vault.get_pending_admin(), Some(first_candidate.clone()));
    vault.propose_admin(&new_admin);
    assert_eq!(vault.get_pending_admin(), Some(new_admin.clone()));
    assert_eq!(vault.get_vault().admin, admin);

    env.set_auths(&[]);
    // Overwritten candidate cannot accept
    assert_eq!(
        vault
            .mock_auths(&[MockAuth {
                address: &first_candidate,
                invoke: &MockAuthInvoke {
                    contract: &cid,
                    fn_name: "accept_admin",
                    args: ().into_val(&env),
                    sub_invokes: &[],
                },
            }])
            .try_accept_admin(),
        Err(Err(soroban_sdk::InvokeError::Abort))
    );
    // Bystander cannot accept
    assert_eq!(
        vault
            .mock_auths(&[MockAuth {
                address: &bystander,
                invoke: &MockAuthInvoke {
                    contract: &cid,
                    fn_name: "accept_admin",
                    args: ().into_val(&env),
                    sub_invokes: &[],
                },
            }])
            .try_accept_admin(),
        Err(Err(soroban_sdk::InvokeError::Abort))
    );
    // Old admin still controls freeze before acceptance
    vault
        .mock_auths(&[MockAuth {
            address: &admin,
            invoke: &MockAuthInvoke {
                contract: &cid,
                fn_name: "set_frozen",
                args: (true,).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .set_frozen(&true);
    assert!(vault.get_vault().frozen);

    // Intended recipient accepts and becomes sole admin
    vault
        .mock_auths(&[MockAuth {
            address: &new_admin,
            invoke: &MockAuthInvoke {
                contract: &cid,
                fn_name: "accept_admin",
                args: ().into_val(&env),
                sub_invokes: &[],
            },
        }])
        .accept_admin();
    assert_eq!(vault.get_vault().admin, new_admin);
    assert_eq!(vault.get_pending_admin(), None);

    // Old admin is now rejected; new admin can unfreeze
    assert_eq!(
        vault
            .mock_auths(&[MockAuth {
                address: &admin,
                invoke: &MockAuthInvoke {
                    contract: &cid,
                    fn_name: "set_frozen",
                    args: (false,).into_val(&env),
                    sub_invokes: &[],
                },
            }])
            .try_set_frozen(&false),
        Err(Err(soroban_sdk::InvokeError::Abort))
    );
    vault
        .mock_auths(&[MockAuth {
            address: &new_admin,
            invoke: &MockAuthInvoke {
                contract: &cid,
                fn_name: "set_frozen",
                args: (false,).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .set_frozen(&false);
    assert!(!vault.get_vault().frozen);
}
