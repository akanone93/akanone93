// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The requirements of agreements, payout accounts, payouts and their ends, one case each.

use kit_contract::{Admitted, Approval, Caller, Code, Declared, testing::Ask};
use kit_ids::{Clock, Instant, SystemClock};
use kit_money::{Currency, Money};
use settlement::SettlementBatchDecision::Release;
use settlement::*;

use crate::faults::{events, released, resume, set_account};
use crate::world::{MERCHANT, World, admitted, agreement, entry, line};
use crate::{approve, state};

const FIRST: &str = "xac_01m8qedc00e008000000000001";
const SECOND: &str = "xac_01m8qedc00e008000000000002";

/// The confirmation of the owner as the samples have it.
pub(crate) fn confirmation() -> kit_contract::Confirmation {
    let request: Option<SetPayoutAccountRequest> = kit_contract::suite::request::<
        op::SetPayoutAccount,
    >(CASES, "a payout account is registered");
    request.unwrap().confirmation
}

fn now() -> i64 {
    SystemClock.now().unix_millis()
}

async fn agree(world: &World, agreed: &Agreement) {
    let mut context = world.context();
    let stored = world.module.put_agreement(&mut context, agreed).await;
    stored.unwrap().unwrap();
}

/// A world whose merchant is paid to an account, with no account yet.
pub(crate) async fn to_account() -> World {
    let world = World::new().await;
    let mut agreed = agreement(100, 0);
    (agreed.to_wallet, agreed.destination_id) = (false, None);
    agree(&world, &agreed).await;
    world
}

fn request(amount: i64, pay_to: SettlementPayTo, to: Option<&str>) -> PayOutNowRequest {
    let etb = Currency::parse("ETB").unwrap();
    PayOutNowRequest {
        counterparty: Code::parse(MERCHANT).unwrap(),
        amount: Money::new(etb, amount),
        charge: Money::new(etb, 2300),
        pay_to,
        destination_id: to.map(|t| Code::parse(t).unwrap()),
        reason_code: None,
    }
}

async fn now_or_why(world: &World, key: u32, request: PayOutNowRequest) -> String {
    let call: Admitted<op::PayOutNow> = admitted(Caller::Merchant, key);
    let mut context = world.context();
    let done = world.module.pay_out_now(&mut context, &call, request).await;
    done.map_or_else(|why| format!("{why:?}"), |_| String::new())
}

fn paid_to(world: &World) -> Vec<String> {
    let sent = world.parts.state().submitted.clone();
    sent.into_iter().map(|s| s.2).collect()
}

fn column(world: &World, columns: &str) -> String {
    world.ask(&format!(
        "SELECT {columns} FROM settlement.batch WHERE state <> 'open' ORDER BY number"
    ))
}

// Verifies: STL-001.
#[tokio::test]
async fn each_batch_has_the_one_version_that_its_lines_were_posted_under() {
    let world = World::agreed(100, 0).await;
    world.parts.state().money_step = Some(1);
    let (second, third) = (now() - 60_000, now() - 30_000);
    for from in [second, third] {
        let mut newer = agreement(100, 0);
        newer.valid_from = Instant::from_unix_millis(from).unwrap();
        agree(&world, &newer).await;
    }
    {
        let mut parts = world.parts.state();
        parts.lines = (1..=3).map(|n| line(n, 1_000 * n, 0, 0)).collect();
        for (line, at) in parts.lines.iter_mut().zip([second - 1, second, third]) {
            line.posted_at = Instant::from_unix_millis(at).unwrap();
        }
    }
    // The first batch is of the version that was in force when it was opened.
    let mut context = world.context();
    for _ in 0..3 {
        let cut = world.module.cut_off(&mut context, MERCHANT, "ETB");
        cut.await.unwrap();
    }
    let rows = column(&world, "agreement_version, seq_from, seq_to");
    assert_eq!(rows.lines().count(), 3, "{rows}");
    let versions = column(&world, "seq_to - seq_from + 1");
    assert_eq!(versions.replace('\n', ""), "111", "{rows}");
}

// Verifies: STL-001, STL-003.
#[tokio::test]
async fn a_version_that_changes_after_the_cut_off_does_not_move_the_payout() {
    let world = World::agreed(100, 0).await;
    world.parts.state().lines = vec![line(1, 500_000, 0, 0)];
    let id = world.cut().await.unwrap();
    let mut newer = agreement(100, 0);
    newer.destination_id = Some("wallet-2".to_owned());
    newer.valid_from = Instant::from_unix_millis(now() - 1_000).unwrap();
    agree(&world, &newer).await;
    assert!(approve(&world, &id, 1, Release).await);
    resume(&world).await;
    assert_eq!(paid_to(&world), ["wallet-1"]);
}

// Verifies: STL-003.
// Example: STL-003/a.
#[tokio::test]
async fn an_account_comes_only_with_the_confirmation_that_the_guard_takes() {
    let world = to_account().await;
    assert!(set_account(&world, FIRST, 2).await);
    assert_eq!(world.parts.state().confirmed, [confirmation()]);
    world.parts.state().register_fails = true;
    assert!(!set_account(&world, SECOND, 3).await);
    let known = "SELECT count(*) FROM settlement.payout_account";
    assert_eq!(world.ask(known), "1");
    released(&world, 4_000_000).await;
    resume(&world).await;
    assert_eq!(paid_to(&world), [FIRST]);
}

// Verifies: STL-003, STL-020, STL-021.
#[tokio::test]
async fn an_account_changed_shortly_before_the_payout_is_not_paid_without_two_people() {
    let world = to_account().await;
    assert!(set_account(&world, FIRST, 2).await);
    released(&world, 500_000).await;
    resume(&world).await;
    // The new account still waits: the one before stays in use.
    let mut waiting = entry(SECOND, MERCHANT, crate::world::PARTY);
    waiting.active = false;
    waiting.usable_from = Instant::from_unix_millis(now() + 86_400_000).ok();
    world
        .parts
        .state()
        .accounts
        .insert(SECOND.to_owned(), waiting.clone());
    assert!(set_account(&world, SECOND, 3).await);
    world.parts.state().lines.push(line(2, 500_000, 0, 0));
    world.cut().await.unwrap();
    assert_eq!(paid_to(&world), [FIRST, FIRST]);
    // It is active now, and young: the rule alone does not pay it.
    waiting.active = true;
    waiting.usable_from = Instant::from_unix_millis(now() - 3_600_000).ok();
    world
        .parts
        .state()
        .accounts
        .insert(SECOND.to_owned(), waiting);
    world.parts.state().lines.push(line(3, 500_000, 0, 0));
    let id = world.cut().await.unwrap();
    assert_eq!(state(&world, &id), "held");
    assert_eq!(paid_to(&world).len(), 2);
    // One person alone does not reach the module.
    let alone = Ask::new(op::ApproveBatch::OPERATION, Caller::Staff)
        .unwrap()
        .showing(&[Approval::Permission, Approval::Reason])
        .call()
        .unwrap();
    assert!(Admitted::<op::ApproveBatch>::check(&alone).is_err());
}

// Verifies: STL-004.
// Example: STL-004/a.
#[tokio::test]
async fn without_an_active_account_the_batch_waits_and_is_then_paid_once() {
    let world = to_account().await;
    let id = released(&world, 520_000).await;
    resume(&world).await;
    assert_eq!(state(&world, &id), "approved");
    assert_eq!(world.parts.state().holds, [520_000]);
    world.parts.state().lines.push(line(2, 90_000, 0, 0));
    let now_to = |to| request(87_700, SettlementPayTo::Account, to);
    let why = now_or_why(&world, 3, now_to(None)).await;
    assert!(why.contains("WLT-1252"), "{why}");
    let mut waiting = entry(FIRST, MERCHANT, crate::world::PARTY);
    waiting.active = false;
    waiting.usable_from = Instant::from_unix_millis(now() + 3_600_000).ok();
    world
        .parts
        .state()
        .accounts
        .insert(FIRST.to_owned(), waiting.clone());
    assert!(set_account(&world, FIRST, 4).await);
    let why = now_or_why(&world, 5, now_to(Some(FIRST))).await;
    assert!(why.contains("WLT-1253"), "{why}");
    resume(&world).await;
    assert_eq!(state(&world, &id), "approved");
    waiting.active = true;
    world
        .parts
        .state()
        .accounts
        .insert(FIRST.to_owned(), waiting);
    resume(&world).await;
    resume(&world).await;
    assert_eq!(state(&world, &id), "paid");
    assert_eq!(paid_to(&world), [FIRST]);
}

// Verifies: STL-024.
#[tokio::test]
async fn a_failed_payout_leaves_the_money_and_says_why_and_what_next() {
    let world = to_account().await;
    assert!(set_account(&world, FIRST, 2).await);
    let id = released(&world, 500_000).await;
    world.parts.state().fail_next = true;
    resume(&world).await;
    resume(&world).await;
    assert_eq!(state(&world, &id), "failed");
    assert_eq!(world.parts.state().holds, [500_000]);
    let told = world.ask(
        "SELECT to_jsonb(o)::text FROM settlement.kit_outbox o WHERE kind LIKE '%batchFailed%'",
    );
    assert!(told.contains("refused_by_bank"), "{told}");
    assert!(told.contains("check_account"), "{told}");
    world.cut().await;
    let next = "SELECT payout + carried_in + carried_out FROM settlement.batch WHERE number = 2";
    assert_eq!(world.ask(next), "0");
    assert!(set_account(&world, SECOND, 3).await);
    resume(&world).await;
    assert_eq!(state(&world, &id), "paid");
    let attempts = "SELECT attempt, outcome FROM settlement.payout ORDER BY attempt";
    assert_eq!(world.ask(attempts), "1|failed\n2|completed");
}

// Verifies: STL-025.
// Example: STL-025/a.
#[tokio::test]
async fn a_returned_payout_is_a_line_of_the_next_batch_and_waits_for_the_owner() {
    let world = to_account().await;
    assert!(set_account(&world, FIRST, 2).await);
    let id = released(&world, 800_000).await;
    resume(&world).await;
    let movement = world.ask("SELECT movement_id FROM settlement.payout");
    let back = Payment::Returned {
        movement_id: movement.clone(),
    };
    let key = format!("{id}.1");
    world.parts.state().payments.insert(key, back);
    let mut context = world.context();
    for _ in 0..2 {
        let told = world.module.payout_returned(&mut context, &movement);
        told.await.unwrap();
    }
    assert_eq!(events(&world, "batchFailed"), "1");
    let returned = Line {
        kind: SettlementLineKind::Return,
        relates_to: Some(movement),
        ..line(2, 800_000, 0, 0)
    };
    world.parts.state().lines.push(returned);
    let next = world.cut().await.unwrap();
    let row = format!("SELECT corrections, payout FROM settlement.batch WHERE id = '{next}'");
    assert_eq!(world.ask(&row), "800000|800000");
    assert_eq!(state(&world, &next), "approved");
    assert_eq!(paid_to(&world).len(), 1);
    assert!(set_account(&world, FIRST, 3).await);
    resume(&world).await;
    assert_eq!(state(&world, &next), "paid");
}

// Verifies: STL-027.
#[tokio::test]
async fn a_payout_at_once_is_shown_first_and_needs_exactly_that_content() {
    let world = World::agreed(100, 0).await;
    released(&world, 500_000).await;
    resume(&world).await;
    world.parts.state().lines.push(line(2, 300_000, 0, 0));
    let prepare = PreparePayOutNowRequest {
        counterparty: Code::parse(MERCHANT).unwrap(),
        currency: Currency::parse("ETB").unwrap(),
        pay_to: SettlementPayTo::Wallet,
    };
    let call: Admitted<op::PreparePayOutNow> = admitted(Caller::Merchant, 3);
    let mut context = world.context();
    let shown = world
        .module
        .prepare_pay_out_now(&mut context, &call, prepare);
    let plan = shown.await.unwrap().plan;
    let to = plan.destination_id.as_ref().map(Code::as_str);
    assert_eq!(
        (plan.amount.minor_units(), plan.charge.minor_units()),
        (297_700, 2300)
    );
    assert_eq!(to, Some("wallet-1"));
    let wallet = SettlementPayTo::Wallet;
    let mut other_charge = request(297_700, wallet, to);
    other_charge.charge = Money::new(plan.charge.currency(), 1);
    let wrong = [
        request(297_700, wallet, None),
        request(297_700, wallet, Some("wallet-2")),
        request(297_699, wallet, to),
        other_charge,
    ];
    for (key, request) in (4..).zip(wrong) {
        let why = now_or_why(&world, key, request).await;
        assert!(why.contains("WLT-0006"), "{why}");
    }
    assert_eq!(
        now_or_why(&world, 8, request(297_700, wallet, to)).await,
        ""
    );
    let row = column(&world, "kind, payout, charge, state");
    assert!(row.ends_with("instant|297700|2300|paid"), "{row}");
}

// Verifies: STL-028.
// Example: STL-028/a.
#[tokio::test]
async fn a_payout_at_once_is_refused_where_it_is_not_offered_or_held() {
    let cases = [
        (3, true, false, "WLT-1254"),
        (0, false, false, "WLT-1254"),
        (0, true, true, "WLT-1255"),
    ];
    for (delay, instant, suspended, code) in cases {
        let world = World::new().await;
        let mut agreed = agreement(100, 0);
        (agreed.delay_days, agreed.instant) = (delay, instant);
        agree(&world, &agreed).await;
        world.parts.state().lines = vec![line(1, 150_000, 0, 0)];
        world.parts.state().suspended = suspended;
        let ask = request(147_700, SettlementPayTo::Wallet, Some("wallet-1"));
        let why = now_or_why(&world, 2, ask).await;
        assert!(why.contains(code), "{why}");
        assert_eq!(world.parts.state().submitted.len(), 0);
    }
}

// Verifies: STL-030.
#[tokio::test]
async fn the_end_of_a_contract_pays_the_rest_and_the_reserve_when_it_is_due() {
    let world = World::agreed(10_000, 100_000).await;
    world.parts.state().lines = vec![line(1, 5_000, 0, 0)];
    let mut context = world.context();
    let ended = world.module.end_contract(&mut context, MERCHANT, "ETB");
    ended.await.unwrap();
    // Below the minimum, and paid all the same.
    let id = world.cut().await.unwrap();
    assert!(approve(&world, &id, 1, Release).await);
    resume(&world).await;
    world.cut().await.unwrap();
    assert_eq!(paid_to(&world).len(), 1);
    world.parts.state().today = "2027-03-02".to_owned();
    world.cut().await.unwrap();
    let rows = column(&world, "kind, payout, reserve_released, state");
    let want = "closing|4500|0|paid\nclosing|0|0|carried\nclosing|500|500|paid";
    assert_eq!(rows, want);
}

// Verifies: STL-010, STL-014.
#[tokio::test]
async fn a_refund_and_a_chargeback_after_the_cut_off_go_into_the_next_batch() {
    let world = World::agreed(100, 0).await;
    world.parts.state().lines = vec![line(1, 500_000, 0, 0)];
    let id = world.cut().await.unwrap();
    let paid = world
        .parts
        .state()
        .lines
        .first()
        .unwrap()
        .movement_id
        .clone();
    let back = |seq, kind, amount: i64| Line {
        kind,
        relates_to: Some(paid.clone()),
        ..line(seq, -amount, 0, 0)
    };
    let lines = [
        back(2, SettlementLineKind::Refund, 100_000),
        back(3, SettlementLineKind::Chargeback, 500_000),
    ];
    world.parts.state().lines.extend(lines);
    assert!(approve(&world, &id, 1, Release).await);
    resume(&world).await;
    assert_eq!(world.parts.state().submitted.first().unwrap().1, 500_000);
    world.cut().await.unwrap();
    world.parts.state().lines.push(line(4, 700_000, 0, 0));
    world.cut().await.unwrap();
    let rows = column(
        &world,
        "refunds, chargebacks, carried_in, payout, carried_out",
    );
    let want = "0|0|0|500000|0\n100000|500000|0|0|-600000\n0|0|-600000|100000|0";
    assert_eq!(rows, want);
}

// Verifies: STL-015, STL-016.
#[tokio::test]
async fn fees_above_the_amount_pay_nothing_and_are_recovered_from_the_next() {
    let world = World::agreed(100, 0).await;
    let fee = Line {
        kind: SettlementLineKind::Fee,
        ..line(2, -500, 0, 0)
    };
    world.parts.state().lines = vec![line(1, 100, 0, 0), fee];
    world.cut().await.unwrap();
    assert_eq!(
        column(&world, "payout, carried_out, state"),
        "0|-400|carried"
    );
    world.parts.state().lines.push(line(3, 1_000, 0, 0));
    let id = world.cut().await.unwrap();
    let row = format!("SELECT payout, carried_in FROM settlement.batch WHERE id = '{id}'");
    assert_eq!(world.ask(&row), "600|-400");
}

// Verifies: STL-022, STL-029.
// Example: STL-029/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_workers_and_a_cut_off_beside_a_payout_at_once_pay_one_time() {
    let world = World::agreed(100, 0).await;
    released(&world, 500_000).await;
    let (mut a, mut b) = (world.context(), world.context());
    let (first, second) = tokio::join!(world.module.resume(&mut a), world.module.resume(&mut b));
    first.unwrap();
    second.unwrap();
    let sent = world.parts.state().submitted.clone();
    assert!(sent.iter().all(|s| s.0 == sent.first().unwrap().0));
    assert_eq!(world.ask("SELECT count(*) FROM settlement.payout"), "1");
    world.parts.state().lines.push(line(2, 300_000, 0, 0));
    let ask = || request(297_700, SettlementPayTo::Wallet, Some("wallet-1"));
    let (one, two) = tokio::join!(now_or_why(&world, 3, ask()), now_or_why(&world, 3, ask()));
    assert_eq!((one.as_str(), two.as_str()), ("", ""));
    world.parts.state().lines.push(line(3, 300_000, 0, 0));
    let ((), _) = tokio::join!(
        async { drop(world.cut().await) },
        now_or_why(&world, 4, ask())
    );
    let held = "SELECT count(*) FROM settlement.batch_line WHERE account_seq = 3";
    assert_eq!(world.ask(held), "1");
    let gross = "SELECT sum(gross) FROM settlement.batch WHERE state <> 'open'";
    assert_eq!(world.ask(gross), "1100000");
}

// Verifies: STL-010, STL-013.
#[tokio::test]
async fn a_currency_with_any_number_of_decimals_loses_no_unit() {
    for currency in ["XAF", "ETB", "BHD"] {
        let world = World::new().await;
        let mut agreed = agreement(1, 100_000);
        currency.clone_into(&mut agreed.currency);
        agree(&world, &agreed).await;
        world.parts.state().currency = Some(currency.to_owned());
        world.parts.state().lines = vec![line(1, 1_234_567, 19, 3)];
        let mut context = world.context();
        let cut = world.module.cut_off(&mut context, MERCHANT, currency);
        let id = cut.await.unwrap().unwrap();
        assert!(approve(&world, &id, 1, Release).await, "{currency}");
        resume(&world).await;
        let row = column(
            &world,
            "currency, payout + reserve_kept, reserve_kept, state",
        );
        assert_eq!(row, format!("{currency}|1234545|123454|paid"));
    }
}
