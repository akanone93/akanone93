// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Batches, decisions and payouts on a real database, and what the database itself refuses.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::type_complexity,
    clippy::large_futures,
    clippy::disallowed_types,
    clippy::struct_excessive_bools,
    clippy::as_conversions,
    clippy::arithmetic_side_effects,
    clippy::unused_async_trait_impl,
    reason = "a test may stop at a broken answer; its parts are plain"
)]

mod carried;
mod compare;
mod contradicted;
mod crash;
mod database;
mod delay;
mod end;
mod far;
mod faults;
mod floats;
mod imports;
mod interface;
mod orders;
mod own;
mod random;
mod rows;
mod samples;
mod shown;
mod stops;
mod world;

use kit_contract::Caller;
use kit_db::{check_queries, unused_files};
use kit_money::{Currency, Money};
use settlement::*;
use world::{MERCHANT, World, admitted, agreement, line};

#[tokio::test]
async fn every_query_fits_the_database() {
    let world = World::new().await;
    let found = check_queries(&mut world.context(), settlement::QUERIES)
        .await
        .unwrap();
    assert_eq!(found, Vec::<String>::new());
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let left = unused_files(folder, "queries", settlement::QUERIES).unwrap();
    assert_eq!(left, Vec::<String>::new());
}

pub(crate) async fn approve(
    world: &World,
    id: &str,
    key: u32,
    decision: SettlementBatchDecision,
) -> bool {
    let request = ApproveBatchRequest {
        batch_ids: vec![kit_ids::SettlementBatchId::parse(id).unwrap()],
        decision,
        reason_code: kit_contract::Code::parse("checked").unwrap(),
    };
    let admitted = admitted::<op::ApproveBatch>(Caller::Staff, key);
    let module = world.module.clone();
    world
        .context()
        .transaction_boxed(kit_db::Cause::operation("settlement.ApproveBatch"), |tx| {
            let (module, admitted, request) = (module.clone(), &admitted, request.clone());
            Box::pin(async move {
                let done = module.approve_batch(tx, admitted, request).await;
                done.map_err(|_| Refused::Operation)
            })
        })
        .await
        .is_ok()
}

#[derive(Debug)]
enum Refused {
    Operation,
    Database,
}

impl From<kit_db::DbError> for Refused {
    fn from(_: kit_db::DbError) -> Self {
        Self::Database
    }
}

pub(crate) fn state(world: &World, id: &str) -> String {
    world.ask(&format!(
        "SELECT state FROM settlement.batch WHERE id = '{id}'"
    ))
}

/// A first payout waits for two people; after their release it is paid once.
pub(crate) async fn paid_once(world: &World) -> String {
    world.parts.state().lines = vec![line(1, 1_000_000, 15_000, 2_250)];
    let id = world.cut().await.unwrap();
    assert_eq!(state(world, &id), "held");
    assert!(approve(world, &id, 1, SettlementBatchDecision::Release).await);
    world.module.resume(&mut world.context()).await.unwrap();
    assert_eq!(state(world, &id), "paid");
    id
}

// Verifies: STL-021, STL-022.
#[tokio::test]
async fn a_held_batch_needs_two_people_and_is_paid_once() {
    let world = World::agreed(100, 0).await;
    world.parts.state().may_decide = false;
    world.parts.state().lines = vec![line(1, 1_000_000, 15_000, 2_250)];
    let id = world.cut().await.unwrap();
    assert!(!approve(&world, &id, 1, SettlementBatchDecision::Release).await);
    world.module.resume(&mut world.context()).await.unwrap();
    assert_eq!(state(&world, &id), "held");
    assert_eq!(world.parts.state().submitted.len(), 0);
    world.parts.state().may_decide = true;
    assert!(approve(&world, &id, 2, SettlementBatchDecision::Release).await);
    for _ in 0..3 {
        world.module.resume(&mut world.context()).await.unwrap();
    }
    assert_eq!(state(&world, &id), "paid");
    assert_eq!(world.parts.state().submitted.len(), 1);
    assert_eq!(world.parts.state().submitted.first().unwrap().1, 982_750);
    let events = "SELECT count(*) FROM settlement.kit_outbox WHERE kind LIKE '%batchPaid%'";
    assert_eq!(world.ask(events), "1");
}

// Verifies: STL-010, STL-029.
// Example: STL-010/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_jobs_at_one_moment_put_each_line_into_one_batch() {
    let world = World::agreed(100, 0).await;
    world.parts.state().lines = (1..=3).map(|n| line(n, n * 10_000, 0, 0)).collect();
    let (mut a, mut b) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        world.module.cut_off(&mut a, MERCHANT, "ETB"),
        world.module.cut_off(&mut b, MERCHANT, "ETB"),
    );
    first.unwrap();
    second.unwrap();
    assert_eq!(world.ask("SELECT count(*) FROM settlement.batch_line"), "3");
    let sum = "SELECT sum(gross) FROM settlement.batch WHERE state <> 'open'";
    assert_eq!(world.ask(sum), "60000");
    let gaps = "SELECT count(*) FROM settlement.batch a JOIN settlement.batch b \
                ON b.number = a.number + 1 AND b.seq_from <> a.seq_to + 1";
    assert_eq!(world.ask(gaps), "0");
}

// Verifies: STL-011.
#[tokio::test]
async fn a_cut_off_that_fails_stores_nothing() {
    let world = World::agreed(100, 50_000).await;
    world.parts.state().lines = vec![line(1, 100_000, 0, 0)];
    world.parts.state().book_fails = true;
    let mut context = world.context();
    assert!(
        world
            .module
            .cut_off(&mut context, MERCHANT, "ETB")
            .await
            .is_err()
    );
    assert_eq!(world.ask("SELECT count(*) FROM settlement.batch_line"), "0");
    assert_eq!(
        world.ask("SELECT count(*) FROM settlement.batch WHERE state <> 'open'"),
        "0"
    );
    assert_eq!(
        world.ask("SELECT count(*) FROM settlement.reserve_item"),
        "0"
    );
    world.parts.state().book_fails = false;
    world.cut().await.unwrap();
    assert_eq!(
        world.ask("SELECT payout, reserve_kept FROM settlement.batch WHERE number = 1"),
        "95000|5000"
    );
}

// Verifies: STL-013, STL-015, STL-016.
// Example: STL-016/a.
#[tokio::test]
async fn reserve_debt_and_minimum_lose_no_unit() {
    let world = World::agreed(10_000, 100_000).await;
    world.parts.state().lines = vec![line(1, 6_450, 0, 0)];
    let id = world.cut().await.unwrap();
    assert_eq!(state(&world, &id), "carried");
    let row = "SELECT reserve_kept, payout, carried_out FROM settlement.batch WHERE number = 1";
    assert_eq!(world.ask(row), "645|0|5805");
    world.parts.state().lines.push(line(2, 200_005, 0, 0));
    world.parts.state().debt = 35_000;
    world.cut().await.unwrap();
    // 200005 + 5805 - 35000 = 170810; the reserve is 10% of 200005, rounded half to even.
    let row = "SELECT carried_in, debt_recovered, reserve_kept, payout FROM settlement.batch \
               WHERE number = 2";
    assert_eq!(world.ask(row), "5805|35000|20000|150810");
    // Both parts are released in the first cut-off after their days.
    world.parts.state().today = "2027-03-02".to_owned();
    world.cut().await.unwrap();
    let row =
        "SELECT reserve_released, payout + carried_out FROM settlement.batch WHERE number = 3";
    assert_eq!(world.ask(row), "20645|20645");
    assert_eq!(world.parts.state().reserve, 0);
}

// Verifies: STL-012.
#[tokio::test]
async fn a_batch_that_differs_is_held_and_nothing_is_paid() {
    let world = World::agreed(100, 0).await;
    // A gap in the numbers of the ledger.
    world.parts.state().lines = vec![line(1, 50_000, 0, 0), line(3, 50_000, 0, 0)];
    let id = world.cut().await.unwrap();
    assert_eq!(state(&world, &id), "held");
    assert_eq!(
        world.ask("SELECT kind FROM settlement.exception"),
        "batch_differs"
    );
    assert!(!approve(&world, &id, 1, SettlementBatchDecision::Release).await);
    assert!(!approve(&world, &id, 2, SettlementBatchDecision::Carry).await);
    assert_eq!(world.parts.state().submitted.len(), 0);
}

// Verifies: STL-022, STL-023.
// Example: STL-023/a.
#[tokio::test]
async fn an_unknown_outcome_stays_paying_and_is_never_sent_as_a_new_payment() {
    let world = World::agreed(100, 0).await;
    world.parts.state().lines = vec![line(1, 1_200_000, 0, 0)];
    let id = world.cut().await.unwrap();
    assert!(approve(&world, &id, 1, SettlementBatchDecision::Release).await);
    world.parts.state().lose_answer = true;
    for _ in 0..3 {
        world.module.resume(&mut world.context()).await.unwrap();
    }
    assert_eq!(state(&world, &id), "paying");
    assert_eq!(world.parts.state().submitted.len(), 1);
    // The next cut-off does not contain the amount under way.
    world.cut().await;
    let next = "SELECT payout + carried_out + carried_in FROM settlement.batch WHERE number = 2";
    assert_eq!(world.ask(next), "0");
    world.parts.state().lose_answer = false;
    world.module.resume(&mut world.context()).await.unwrap();
    assert_eq!(state(&world, &id), "paid");
    assert_eq!(world.parts.state().submitted.len(), 1);
}

// Verifies: STL-022, STL-024.
#[tokio::test]
async fn a_stop_before_the_submission_sends_the_same_key_once() {
    let world = World::agreed(100, 0).await;
    world.parts.state().lines = vec![line(1, 500_000, 0, 0)];
    let id = world.cut().await.unwrap();
    assert!(approve(&world, &id, 1, SettlementBatchDecision::Release).await);
    world.parts.state().lose_answer = true;
    world.module.resume(&mut world.context()).await.unwrap();
    // `movement` never got it: as after a stop between the order and the submission.
    world.parts.state().payments.clear();
    world.parts.state().lose_answer = false;
    world.module.resume(&mut world.context()).await.unwrap();
    let sent = world.parts.state().submitted.clone();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent.first().unwrap().0, sent.last().unwrap().0);
    assert_eq!(state(&world, &id), "paid");
    assert_eq!(world.ask("SELECT count(*) FROM settlement.payout"), "1");
}

// Verifies: STL-010, STL-022, STL-021.
#[tokio::test]
async fn the_database_refuses_what_would_pay_twice_or_change_a_decision() {
    let world = World::agreed(100, 0).await;
    let id = paid_once(&world).await;
    let why = world.refused(&format!(
        "INSERT INTO settlement.payout (batch_id, attempt, amount, currency, pay_to, \
         destination_id, outcome) VALUES ('{id}', 2, 1, 'ETB', 'wallet', 'w', 'pending')"
    ));
    assert!(why.contains("next attempt"), "{why}");
    let why = world.refused(&format!(
        "UPDATE settlement.batch SET payout = payout + 1 WHERE id = '{id}'"
    ));
    assert!(why.contains("finished batch"), "{why}");
    world.parts.state().lines.push(line(2, 4_000_000, 0, 0));
    world.cut().await.unwrap();
    let held = "WHERE number = 2";
    let why = world.refused(&format!("UPDATE settlement.batch SET payout = 1 {held}"));
    assert!(why.contains("fixed at its cut-off"), "{why}");
    let why = world.refused(&format!(
        "UPDATE settlement.batch SET state = 'approved', decided_by = 'staff', \
         first_signer = 'a', second_signer = 'a' {held}"
    ));
    assert!(why.contains("two_people"), "{why}");
    let why = world.refused(&format!(
        "UPDATE settlement.batch SET state = 'paid' {held}"
    ));
    assert!(why.contains("does not go this way"), "{why}");
    let why = world.refused(
        "INSERT INTO settlement.batch_line (batch_id, account_id, account_seq, movement_id, \
         kind, reference, gross, fee, tax, net) SELECT id, account_id, 1, 'm', 'payment', 'r', \
         1, 0, 0, 1 FROM settlement.batch WHERE state = 'open'",
    );
    assert!(why.contains("open batch"), "{why}");
}

// Verifies: STL-026.
#[tokio::test]
async fn a_suspension_holds_what_is_not_yet_paying() {
    let world = World::agreed(100, 0).await;
    world.parts.state().lines = vec![line(1, 500_000, 0, 0)];
    let id = world.cut().await.unwrap();
    assert!(approve(&world, &id, 1, SettlementBatchDecision::Release).await);
    world
        .module
        .status_changed(&mut world.context(), MERCHANT, true)
        .await
        .unwrap();
    world.module.resume(&mut world.context()).await.unwrap();
    assert_eq!(state(&world, &id), "held");
    assert_eq!(world.parts.state().submitted.len(), 0);
}

fn at_once(amount: i64) -> PayOutNowRequest {
    let etb = Currency::parse("ETB").unwrap();
    PayOutNowRequest {
        counterparty: kit_contract::Code::parse(MERCHANT).unwrap(),
        amount: Money::new(etb, amount),
        charge: Money::new(etb, 2300),
        pay_to: SettlementPayTo::Wallet,
        destination_id: Some(kit_contract::Code::parse("wallet-1").unwrap()),
        reason_code: None::<kit_contract::Code>,
    }
}

// Verifies: STL-027, STL-028, STL-029.
#[tokio::test]
async fn a_payout_at_once_is_only_what_was_confirmed_and_one_a_day() {
    let world = World::agreed(100, 0).await;
    paid_once(&world).await;
    world.parts.state().lines.push(line(2, 300_000, 0, 0));
    let call = |key| admitted::<op::PayOutNow>(Caller::Merchant, key);
    let mut context = world.context();
    let wrong = world
        .module
        .pay_out_now(&mut context, &call(2), at_once(297_701))
        .await;
    assert!(wrong.is_err());
    assert_eq!(
        world.ask("SELECT count(*) FROM settlement.batch WHERE kind = 'instant'"),
        "0"
    );
    let first = world
        .module
        .pay_out_now(&mut context, &call(3), at_once(297_700))
        .await
        .unwrap();
    let again = world
        .module
        .pay_out_now(&mut context, &call(3), at_once(297_700))
        .await
        .unwrap();
    assert_eq!(first.batch.id, again.batch.id);
    assert_eq!(world.parts.state().submitted.len(), 2);
    // The same key with other content, and a second one on the same day.
    let other = world
        .module
        .pay_out_now(&mut context, &call(3), at_once(1))
        .await;
    assert!(other.is_err());
    world.parts.state().lines.push(line(3, 300_000, 0, 0));
    let second = world
        .module
        .pay_out_now(&mut context, &call(4), at_once(297_700))
        .await;
    assert!(format!("{second:?}").contains("WLT-1254"), "{second:?}");
    // A charge above the amount pays nothing and never goes below zero.
    let world = World::agreed(100, 0).await;
    world.parts.state().lines = vec![line(1, 100, 0, 0)];
    let mut context = world.context();
    let nothing = world
        .module
        .pay_out_now(&mut context, &call(5), at_once(0))
        .await;
    assert!(format!("{nothing:?}").contains("WLT-1251"), "{nothing:?}");
}

// Verifies: STL-001, STL-002.
#[tokio::test]
async fn a_bad_agreement_is_refused_and_named() {
    let world = World::agreed(100, 0).await;
    let mut context = world.context();
    let mut bad = agreement(100, 0);
    bad.schedule = "never".to_owned();
    let found = world
        .module
        .put_agreement(&mut context, &bad)
        .await
        .unwrap();
    assert_eq!(found, Err(settlement::Refused("schedule")));
    let found = world
        .module
        .put_agreement(&mut context, &agreement(100, 1_000_001))
        .await;
    assert_eq!(found.unwrap(), Err(settlement::Refused("reserve_share")));
    let mut second = agreement(100, 0);
    second.agreement_id = "00000000-0000-4000-8000-000000000002".to_owned();
    let found = world
        .module
        .put_agreement(&mut context, &second)
        .await
        .unwrap();
    assert_eq!(found, Err(settlement::Refused("counterparty")));
    assert_eq!(world.ask("SELECT count(*) FROM settlement.agreement"), "1");
}
