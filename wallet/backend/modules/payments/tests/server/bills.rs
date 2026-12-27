// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Checking a bill: refusals, hostile answers, limits and reports.

use std::sync::atomic::Ordering;

use kit_contract::{Caller, Halt, Refusal, Wire};
use kit_money::{Currency, Money};
use payments::{
    Bill, BillFound, GetBillRequest, GetBillResponse, Holder, PaymentApi, PaymentError,
    ReportBillMismatchRequest, op,
};
use serde_json::json;

use crate::stubs::{biller, money};
use crate::world::World;

/// A world with a catalogue of one biller that reads bills; its ID.
pub(crate) async fn world() -> (World, String) {
    let world = World::new().await;
    world
        .stub
        .set(|s| s.billers = vec![biller("water", "Water Office")]);
    let mut ctx = world.context();
    assert!(world.module.refresh_catalogue(&mut ctx).await.unwrap());
    let id = world.db.ask("SELECT id FROM payment.biller");
    (world, id)
}

/// The reference of an account as the biller gets it.
pub(crate) fn reference(account: &str) -> String {
    format!("account={account}")
}

pub(crate) fn bill(account: &str, number: Option<&str>, amount: i64) -> Bill {
    Bill {
        reference: reference(account),
        bill_no: number.map(str::to_owned),
        amount_due: money(amount),
        due_date: Some("2026-12-04".to_owned()),
    }
}

pub(crate) fn set_bill(world: &World, account: &str, found: BillFound) {
    world
        .stub
        .set(|s| s.bills.insert(reference(account), found));
}

pub(crate) fn request(biller: &str, account: &str) -> GetBillRequest {
    let value = json!({"billerId": biller, "values": [{"key": "account", "value": account}]});
    GetBillRequest::accept(value).unwrap()
}

pub(crate) async fn check(
    world: &World,
    biller: &str,
    account: &str,
) -> Result<GetBillResponse, String> {
    let mut ctx = world.context();
    let admitted = world.call::<op::GetBill>(Caller::Customer);
    let request = request(biller, account);
    let answer = world.module.get_bill(&mut ctx, &admitted, request).await;
    answer.map_err(|e| format!("{e:?}"))
}

pub(crate) fn refused(error: PaymentError) -> String {
    format!("{:?}", Halt::from(Refusal::Module(error)))
}

#[tokio::test]
async fn a_bill_is_read_masked_and_kept_without_the_reference() {
    // Verifies: PMT-011 (C).
    let (world, id) = world().await;
    set_bill(
        &world,
        "12345678",
        BillFound::Due(bill("12345678", Some("778"), 42_000)),
    );
    world.stub.set(|s| {
        let holder = Holder {
            reference: reference("12345678"),
            name: Some("Abebe Kebede".to_owned()),
        };
        s.holders.insert(reference("12345678"), Some(holder));
    });
    let answer = check(&world, &id, "12345678").await.unwrap();
    let found = answer.bill;
    assert_eq!(found.customer_name_masked.unwrap().as_str(), "A••• K•••");
    assert!(found.name_confirmation_needed);
    assert_eq!(found.amount_due, Some(money(42_000)));
    let stored = world.db.ask(
        "SELECT concat_ws('|', reference_masked, customer_name_masked, \
         (SELECT string_agg(answer, '') FROM payment.request_key)) FROM payment.bill_lookup",
    );
    assert!(!stored.contains("12345678"), "{stored}");
    assert!(!stored.contains("Abebe"));
}

// Verifies: PMT-010, PMT-012, PMT-013.
// Example: PMT-013/a.
#[tokio::test]
async fn what_the_biller_cannot_confirm_prepares_nothing() {
    let (world, id) = world().await;
    let format = check(&world, &id, "12").await.unwrap_err();
    let field = kit_contract::Code::parse("account").unwrap();
    assert_eq!(format, refused(PaymentError::ReferenceFormat { field }));
    assert_eq!(world.stub.asked.load(Ordering::Relaxed), 0, "not asked");
    let unknown = check(&world, &id, "11111111").await.unwrap_err();
    assert_eq!(unknown, refused(PaymentError::ReferenceUnknown));
    set_bill(&world, "22222222", BillFound::NothingDue);
    let nothing = check(&world, &id, "22222222").await.unwrap_err();
    assert_eq!(nothing, refused(PaymentError::NothingToPay));
    // Hostile answers: of another reference, negative, another currency, a broken date.
    let other = bill("99999999", None, 100);
    let negative = bill("33333333", None, -100);
    let mut currency = bill("33333333", None, 100);
    currency.amount_due = Money::new(Currency::parse("USD").unwrap(), 100);
    let mut date = bill("33333333", None, 100);
    date.due_date = Some("2026-13-40".to_owned());
    for bad in [other, negative, currency, date] {
        set_bill(&world, "33333333", BillFound::Due(bad));
        let answer = check(&world, &id, "33333333").await.unwrap_err();
        assert_eq!(answer, refused(PaymentError::BillerNoAnswer));
    }
    set_bill(
        &world,
        "33333333",
        BillFound::Due(bill("33333333", None, 100)),
    );
    world.stub.slow.store(2_500, Ordering::Relaxed);
    let late = check(&world, &id, "33333333").await.unwrap_err();
    assert_eq!(late, refused(PaymentError::BillerNoAnswer));
    world.stub.slow.store(0, Ordering::Relaxed);
    world.stub.down.store(true, Ordering::Relaxed);
    let silent = check(&world, &id, "33333333").await.unwrap_err();
    assert_eq!(silent, refused(PaymentError::BillerNoAnswer));
    let stopped = check(&world, "bil_01m8qedc00e008000000000009", "33333333").await;
    assert_eq!(
        stopped.unwrap_err(),
        refused(PaymentError::BillerNotAvailable)
    );
    assert_eq!(
        world.db.ask("SELECT count(*) FROM payment.bill_lookup"),
        "0"
    );
}

// Verifies: PMT-015 (S).
#[tokio::test(flavor = "multi_thread")]
async fn references_cannot_be_tried_out() {
    let (world, id) = world().await;
    world.stub.rules.lock().unwrap().lookups_per_hour = 5;
    for n in 0..4 {
        let account = format!("4000000{n}");
        let answer = check(&world, &id, &account).await.unwrap_err();
        assert_eq!(answer, refused(PaymentError::ReferenceUnknown));
    }
    // Two at once for the last one.
    let (one, two) = tokio::join!(
        check(&world, &id, "40000008"),
        check(&world, &id, "40000009")
    );
    let answers = [one.unwrap_err(), two.unwrap_err()];
    let limited = refused(PaymentError::TooManyChecks);
    assert_eq!(answers.iter().filter(|a| **a == limited).count(), 1);
    assert_eq!(world.stub.asked.load(Ordering::Relaxed), 5);
    world.age(
        "payment.reference_check",
        "UPDATE payment.reference_check SET checked_at = checked_at - interval '61 minutes'",
    );
    let again = check(&world, &id, "40000001").await.unwrap_err();
    assert_eq!(again, refused(PaymentError::ReferenceUnknown));
}

async fn report(world: &World, lookup: &str, another: bool) -> Result<(), String> {
    let mut ctx = world.context();
    let admitted = if another {
        world.other::<op::ReportBillMismatch>()
    } else {
        world.call::<op::ReportBillMismatch>(Caller::Customer)
    };
    let value = json!({"lookupId": lookup, "wrong": "PAYMENT_MISMATCH_AMOUNT"});
    let request = ReportBillMismatchRequest::accept(value).unwrap();
    let module = &world.module;
    ctx.transaction_boxed(
        kit_db::Cause::operation("payment.ReportBillMismatch"),
        |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                let done = module.report_bill_mismatch(tx, admitted, request).await;
                Ok::<_, kit_db::DbError>(done.map(drop).map_err(|e| format!("{e:?}")))
            })
        },
    )
    .await
    .unwrap()
}

// Verifies: PMT-016 (I).
#[tokio::test]
async fn a_wrong_bill_is_reported_once_and_only_by_its_reader() {
    let (world, id) = world().await;
    set_bill(
        &world,
        "12345678",
        BillFound::Due(bill("12345678", None, 500)),
    );
    let found = check(&world, &id, "12345678").await.unwrap().bill;
    let lookup = found.lookup_id.as_str();
    assert!(report(&world, lookup, true).await.is_err());
    report(&world, lookup, false).await.unwrap();
    report(&world, lookup, false).await.unwrap();
    assert_eq!(world.db.ask("SELECT count(*) FROM payment.mismatch"), "1");
    let events = "SELECT count(*) FROM kit.changes WHERE relation LIKE '%outbox%'";
    assert_ne!(world.db.ask(events), "");
}
