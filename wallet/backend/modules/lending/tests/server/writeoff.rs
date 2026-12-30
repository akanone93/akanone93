// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Write-off and fraud: two persons, the whole claim, later payments, and what the database
//! refuses.

use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use jiff::civil::date;
use kit_contract::testing::Ask;
use kit_contract::{Approval, Caller};
use kit_flow::Boundaries;
use kit_ids::{LoanId, MovementId};
use kit_money::Money;
use lending::ports::{Paid, Received};
use serde_json::{Value, json};

use crate::fakes::{WALLET, xaf};
use crate::stops::StopAt;
use crate::world::{World, operation};

const LOAN: &str = "lon_01m8qedc00e008000000000001";

fn signing(name: &str) -> Ask {
    let ask = Ask::new(operation(name), Caller::Staff).unwrap();
    ask.showing(&[Approval::FourEyes, Approval::Reason])
}

fn off(amount: &str) -> Value {
    json!({"loanId": LOAN, "reasonCode": "lost",
        "amount": {"currencyCode": "XAF", "minorUnits": amount}})
}

async fn repay(world: &World, number: u8, amount: i64) {
    let movement = format!("mov_01m8qedc00e00800000000000{number}");
    let movement = MovementId::parse(&movement).unwrap();
    let paid = Received {
        loan: LoanId::parse(LOAN).unwrap(),
        amount: Money::new(xaf(), amount),
        authorised_on: date(2026, 12, 1),
        source: WALLET.to_owned(),
        kind: Paid::Repayment,
    };
    world.outside.get().repayments.insert(movement, paid);
    let mut context = world.context();
    world
        .module
        .follow_repayment(&mut context, movement)
        .await
        .unwrap();
}

async fn tidy(world: &World) {
    world.module.tidy(&mut world.context()).await.unwrap();
}

fn read(world: &World, what: &str) -> String {
    world.db.ask(&format!("SELECT {what} FROM lending.loan"))
}

const STANDS: &str = "state || ' ' || outstanding || ' ' || claim_remaining";

// Verifies: LND-093, LND-110.
#[tokio::test]
async fn a_write_off_needs_two_unrelated_persons_and_the_exact_claim() {
    let world = World::staged("a loan").await;
    world.outside.get().limit = Some(1_000_000);
    let call = |amount: &str| world.call_as(signing("WriteOff"), "WriteOff", off(amount));
    for wrong in ["99999", "100001"] {
        assert_eq!(call(wrong).await, Err("WLT-0002".to_owned()), "{wrong}");
    }
    world.outside.get().related = Some(true);
    assert_eq!(call("100000").await, Err("WLT-1966".to_owned()));
    world.outside.get().related = None;
    assert!(call("100000").await.is_err());
    world.outside.get().related = Some(false);
    world.outside.get().limit = Some(99_999);
    assert_eq!(call("100000").await, Err("WLT-1967".to_owned()));
    assert_eq!(read(&world, STANDS), "active 100000 0");
    for statement in [
        "UPDATE lending.loan SET state = 'written_off'",
        "INSERT INTO lending.writeoff (loan_id, amount, reason, staff, second_staff) \
         SELECT id, 100000, 'x', 'stf_a', 'stf_a' FROM lending.loan",
        "INSERT INTO lending.writeoff (loan_id, amount, reason, staff, second_staff) \
         SELECT id, 1, 'x', 'stf_a', 'stf_b' FROM lending.loan",
    ] {
        assert!(!world.by_the_module(statement).is_empty(), "{statement}");
    }
}

// Verifies: LND-093, LND-094.
#[tokio::test]
async fn later_payments_lessen_the_claim_and_fraud_gives_them_back() {
    let world = World::staged("a loan").await;
    world.outside.get().limit = Some(1_000_000);
    world
        .call_as(signing("WriteOff"), "WriteOff", off("100000"))
        .await
        .unwrap();
    assert_eq!(read(&world, STANDS), "written_off 100000 100000");
    repay(&world, 1, 30_000).await;
    repay(&world, 1, 30_000).await;
    assert_eq!(read(&world, STANDS), "written_off 70000 70000");
    let request = json!({"loanId": LOAN, "reasonCode": "proven"});
    world
        .call_as(signing("ConfirmFraud"), "ConfirmFraud", request)
        .await
        .unwrap();
    assert_eq!(read(&world, STANDS), "cancelled 0 0");
    tidy(&world).await;
    tidy(&world).await;
    let outside = world.outside.get();
    let sent: Vec<_> = outside
        .sent
        .iter()
        .map(|p| (p.kind, p.amount.minor_units()))
        .collect();
    // The repayment after the write-off takes that part of it back; fraud returns it.
    assert_eq!(
        sent,
        [
            ("loan_writeoff", 100_000),
            ("loan_writeoff", 30_000),
            ("loan_fraud_return", 30_000)
        ]
    );
    assert!(outside.sent[1].account.ends_with("_back"));
}

// Verifies: LND-093, LND-094.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_signing_off_leaves_one_effect_after_the_repeat() {
    for (name, request) in [
        ("WriteOff", off("100000")),
        (
            "ConfirmFraud",
            json!({"loanId": LOAN, "reasonCode": "proven"}),
        ),
    ] {
        let shape = "SELECT state || claim_remaining || (SELECT count(*) FROM lending.posting) \
             || (SELECT count(*) FROM lending.kit_outbox) FROM lending.loan";
        let mut whole = None;
        for nth in 0..30_u32 {
            let world = World::staged("a loan").await;
            world.outside.get().limit = Some(1_000_000);
            let mut watched = world.module.clone();
            watched.watched_by(Boundaries::watched(Arc::new(StopAt(AtomicU32::new(nth)))));
            let stopped = World::with(&world, watched);
            let ask = signing(name);
            let body = request.clone();
            let mut first = tokio::task::JoinSet::new();
            first.spawn(async move {
                stopped.call_as(ask, name, body).await.unwrap();
                tidy(&stopped).await;
            });
            let done = first.join_next().await.unwrap();
            // The repeat of an unfinished call; a finished one is refused as changed.
            drop(world.call_as(signing(name), name, request.clone()).await);
            tidy(&world).await;
            let found = world.db.ask(shape);
            let whole = whole.get_or_insert_with(|| found.clone());
            assert_eq!(&found, whole, "{name}, stop {nth}");
            assert_eq!(world.outside.get().movements.len(), 1, "{name}, stop {nth}");
            if nth > 0 && done.is_ok() {
                break;
            }
        }
    }
}

// Verifies: LND-093.
#[tokio::test]
async fn a_later_payment_on_a_written_off_loan_is_a_recovery_in_the_books() {
    let world = World::staged("a loan").await;
    let done = world
        .call_as(signing("WriteOff"), "WriteOff", off("100000"))
        .await;
    assert!(done.is_ok(), "{done:?}");
    // Booked by `movement` as a repayment: that part of the write-off is taken back, once.
    repay(&world, 1, 30_000).await;
    repay(&world, 1, 30_000).await;
    assert_eq!(read(&world, STANDS), "written_off 70000 70000");
    // Booked as a recovery: nothing more to post.
    let movement = MovementId::parse("mov_01m8qedc00e008000000000002").unwrap();
    let paid = Received {
        loan: LoanId::parse(LOAN).unwrap(),
        amount: Money::new(xaf(), 10_000),
        authorised_on: date(2026, 12, 1),
        source: WALLET.to_owned(),
        kind: Paid::Recovery,
    };
    world.outside.get().repayments.insert(movement, paid);
    let mut context = world.context();
    let module = &world.module;
    let booked = module.follow_repayment(&mut context, movement);
    booked.await.unwrap();
    assert_eq!(read(&world, STANDS), "written_off 60000 60000");
    let postings = world.db.ask(
        "SELECT string_agg(amount::text, ',' ORDER BY number) FROM lending.posting \
         WHERE origin = 'writeoff'",
    );
    assert_eq!(postings, "100000,-30000");
    let row = "INSERT INTO lending.removal VALUES ('lon_01m8qedc00e008000000000001')";
    assert!(
        !world.by_the_module(row).is_empty(),
        "no removal without fraud"
    );
}

// Verifies: LND-094.
#[tokio::test]
async fn fraud_asks_the_bureau_to_take_the_record_away_until_it_answers() {
    let world = World::staged("a loan").await;
    let fraud = json!({"loanId": LOAN, "reasonCode": "stolen_identity"});
    world.outside.get().bureau = None;
    let done = world
        .call_as(signing("ConfirmFraud"), "ConfirmFraud", fraud)
        .await;
    assert!(done.is_ok(), "{done:?}");
    tidy(&world).await;
    let open = "SELECT sent::text FROM lending.removal";
    assert_eq!(world.db.ask(open), "false");
    world.outside.get().bureau = Some(());
    tidy(&world).await;
    tidy(&world).await;
    assert_eq!(world.db.ask(open), "true");
    assert_eq!(world.outside.get().removals.len(), 2);
    let back = "UPDATE lending.removal SET sent = false";
    assert!(world.by_the_module(back).contains("a removal stays"));
}

// Verifies: LND-093.
#[tokio::test]
async fn a_failed_posting_raises_a_signal() {
    let world = World::staged("a loan").await;
    world.outside.get().next = lending::ports::Moved::Ended("failed");
    let done = world
        .call_as(signing("WriteOff"), "WriteOff", off("100000"))
        .await;
    assert!(done.is_ok(), "{done:?}");
    tidy(&world).await;
    let signals = world.outside.get().signals.clone();
    assert_eq!(
        signals,
        [("lending.postingFailed", format!("{LOAN}:writeoff:1"))]
    );
}
