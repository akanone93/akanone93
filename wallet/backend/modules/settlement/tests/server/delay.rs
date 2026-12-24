// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The timing `delayed`: a cut-off takes only what is `delay_days` business days old, the
//! younger lines wait for a later batch, and the database refuses anything else.

#![allow(
    clippy::indexing_slicing,
    reason = "the lines of a case are written in the test"
)]

use kit_contract::{Caller, Refusal};
use kit_ids::{Clock, SystemClock};
use settlement::*;

use crate::world::{MERCHANT, World, admitted, agreement, days_ago, line};

/// An agreement that pays what is three business days old.
pub(crate) async fn delayed() -> World {
    let world = World::new().await;
    let mut agreed = agreement(100, 0);
    agreed.delay_days = 3;
    let mut context = world.context();
    let stored = world.module.put_agreement(&mut context, &agreed).await;
    assert_eq!(stored.unwrap(), Ok(1));
    world
}

fn aged(seq: i64, gross: i64, days: i64) -> Line {
    Line {
        posted_at: days_ago(days),
        ..line(seq, gross, 0, 0)
    }
}

/// The batches with a range or a payout: number, first and last line, payout.
fn batches(world: &World) -> String {
    world.ask(
        "SELECT number, seq_from, seq_to, payout FROM settlement.batch \
         WHERE state <> 'open' ORDER BY number",
    )
}

async fn try_cut(world: &World) -> Result<Option<String>, SettlementError> {
    let mut context = world.context();
    world.module.cut_off(&mut context, MERCHANT, "ETB").await
}

// Verifies: STL-010.
#[tokio::test]
async fn younger_lines_stay_for_a_later_batch_without_a_gap() {
    let world = delayed().await;
    world.parts.state().lines = vec![aged(1, 1_000, 9), aged(2, 2_000, 1)];
    world.cut().await.unwrap();
    assert_eq!(batches(&world), "1|1|1|1000");
    let stored = "SELECT delay_bound IS NOT NULL AND cut_at - delay_bound >= \
                  interval '46 hours' FROM settlement.batch WHERE number = 1";
    assert_eq!(world.ask(stored), "t");
    // Still too young: an empty batch, the range does not move.
    world.cut().await.unwrap();
    assert_eq!(batches(&world), "1|1|1|1000\n2|2|1|0");
    world.parts.state().lines[1].posted_at = days_ago(4);
    world.cut().await.unwrap();
    assert_eq!(batches(&world), "1|1|1|1000\n2|2|1|0\n3|2|2|2000");
}

// Verifies: STL-010.
#[tokio::test]
async fn without_a_usable_answer_about_the_days_there_is_no_cut_off() {
    let world = delayed().await;
    world.parts.state().lines = vec![aged(1, 1_000, 9), aged(2, 2_000, 0)];
    let nothing = "SELECT count(*) FROM settlement.batch WHERE state <> 'open'";
    world.parts.state().no_business_days = true;
    assert!(try_cut(&world).await.is_err());
    // A day that is not two calendar days back cannot be three business days back.
    world.parts.state().no_business_days = false;
    world.parts.state().day_end = Some(SystemClock.now().unix_millis());
    assert!(try_cut(&world).await.is_err());
    // A ledger that returns what was not asked for.
    world.parts.state().day_end = None;
    world.parts.state().ignores_until = true;
    assert!(try_cut(&world).await.is_err());
    assert_eq!(world.ask(nothing), "0");
}

// Verifies: STL-001, STL-010.
#[tokio::test]
async fn lines_that_wait_stay_under_the_version_that_they_were_posted_under() {
    let world = delayed().await;
    let from = days_ago(4);
    let mut newer = agreement(100, 0);
    newer.valid_from = from;
    let mut context = world.context();
    let stored = world.module.put_agreement(&mut context, &newer).await;
    assert_eq!(stored.unwrap(), Ok(2));
    world.parts.state().lines = vec![aged(1, 1_000, 9), aged(2, 2_000, 5), aged(3, 3_000, 0)];
    // Holidays: the bound lies before the new version, and the old one stays.
    world.parts.state().day_end = Some(days_ago(6).unix_millis());
    world.cut().await.unwrap();
    world.parts.state().day_end = None;
    for _ in 0..2 {
        world.cut().await.unwrap();
    }
    let rows = world.ask(
        "SELECT agreement_version, seq_from, seq_to FROM settlement.batch \
         WHERE state <> 'open' AND line_count > 0 ORDER BY number",
    );
    assert_eq!(rows, "1|1|1\n1|2|2\n2|3|3");
}

// Verifies: STL-030.
#[tokio::test]
async fn a_closing_batch_waits_for_the_delay_too() {
    let world = delayed().await;
    world.parts.state().lines = vec![aged(1, 1_000, 9), aged(2, 2_000, 1)];
    let mut context = world.context();
    let ended = world.module.end_contract(&mut context, MERCHANT, "ETB");
    ended.await.unwrap();
    world.cut().await.unwrap();
    assert_eq!(batches(&world), "1|1|1|1000");
    world.parts.state().lines[1].posted_at = days_ago(5);
    world.cut().await.unwrap();
    assert_eq!(batches(&world), "1|1|1|1000\n2|2|2|2000");
}

/// A line posted a day ago into the open batch and its close with this bound, in one write.
fn close_with(bound: &str) -> String {
    format!(
        "INSERT INTO settlement.batch_line (batch_id, account_id, account_seq, movement_id, \
         kind, reference, gross, fee, tax, net, posted_at) SELECT id, account_id, seq_from, \
         'm', 'payment', 'r', 100, 0, 0, 100, now() - interval '1 day' FROM settlement.batch \
         WHERE state = 'open'; \
         UPDATE settlement.batch SET state = 'closed', kind = 'regular', seq_to = seq_from, \
         cut_at = now(), business_date = current_date, gross = 100, payout = 100, \
         line_count = 1, lines_hash = sha256('x'), money_step = 1000, delay_bound = {bound} \
         WHERE state = 'open'"
    )
}

// Verifies: STL-010.
#[tokio::test]
async fn the_database_refuses_a_line_that_is_younger_than_the_bound() {
    let world = delayed().await;
    world.cut().await.unwrap();
    for bound in ["now() - interval '3 days'", "now()", "NULL"] {
        let found = world.refused(&close_with(bound));
        assert!(found.contains("younger than the bound"), "{bound}\n{found}");
    }
}

fn own(refusal: Refusal<SettlementError>) -> Option<SettlementError> {
    match refusal {
        Refusal::Module(why) => Some(why),
        Refusal::Passed(_) => None,
    }
}

/// Why the owner gets no payout at once now.
async fn at_once(world: &World) -> SettlementError {
    let call = admitted::<op::PreparePayOutNow>(Caller::Merchant, 9);
    let request = PreparePayOutNowRequest {
        counterparty: kit_contract::Code::parse(MERCHANT).unwrap(),
        currency: kit_money::Currency::parse("ETB").unwrap(),
        pay_to: SettlementPayTo::Wallet,
    };
    let mut context = world.context();
    let done = world
        .module
        .prepare_pay_out_now(&mut context, &call, request)
        .await;
    own(done.unwrap_err()).unwrap()
}

// Verifies: STL-028.
// Example: STL-028/a.
#[tokio::test]
async fn a_refusal_of_a_payout_at_once_names_the_date_of_the_next_payout() {
    let world = delayed().await;
    let next = days_ago(-2);
    world.parts.state().next_payout = Some(next.unix_millis());
    let why = at_once(&world).await;
    assert_eq!(
        why,
        SettlementError::InstantNotOffered { next_payout: next }
    );

    let held = World::agreed(100, 0).await;
    held.parts.state().next_payout = Some(next.unix_millis());
    held.parts.state().suspended = true;
    let why = at_once(&held).await;
    assert_eq!(why, SettlementError::BatchHeld { next_payout: next });
}

// Verifies: STL-028.
#[tokio::test]
async fn a_date_that_cannot_be_the_next_one_is_not_named() {
    let world = delayed().await;
    for claimed in [None, Some(days_ago(1).unix_millis())] {
        world.parts.state().next_payout = claimed;
        world.parts.state().no_next_date = claimed.is_none();
        let call = admitted::<op::PreparePayOutNow>(Caller::Merchant, 9);
        let request = PreparePayOutNowRequest {
            counterparty: kit_contract::Code::parse(MERCHANT).unwrap(),
            currency: kit_money::Currency::parse("ETB").unwrap(),
            pay_to: SettlementPayTo::Wallet,
        };
        let mut context = world.context();
        let done = world
            .module
            .prepare_pay_out_now(&mut context, &call, request)
            .await;
        assert!(own(done.unwrap_err()).is_none(), "{claimed:?}");
    }
}
