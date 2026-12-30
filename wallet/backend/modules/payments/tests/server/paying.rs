// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Paying and outcome: double payment, hostile quotes, unknown outcomes and lost events.

use kit_contract::{Caller, Wire};
use kit_ids::{MovementId, QuoteId};
use payments::{
    BillFound, GetBillerStatisticsRequest, ListPurchasesRequest, MovementNews, MovementSeen,
    PaymentApi, PaymentError, PrepareBillRequest, PrepareBillResponse, Standing, op,
};
use serde_json::{Value, json};

use crate::bills::{bill, check, refused, request, set_bill, world};
use crate::stubs::money;
use crate::world::World;

const WALLET: &str = "wal_01m8qedc00e008000000000001";

/// Reads the bill of an account, which is due over `amount`; the ID of the check.
pub(crate) async fn looked(world: &World, biller: &str, account: &str, amount: i64) -> String {
    let number = format!("n{account}");
    let due = bill(account, Some(&number), amount);
    set_bill(world, account, BillFound::Due(due));
    let found = check(world, biller, account).await.unwrap();
    found.bill.lookup_id.as_str().to_owned()
}

/// The same for another person.
pub(crate) async fn looked_by_another(world: &World, biller: &str, account: &str) -> String {
    let mut ctx = world.context();
    let admitted = world.other::<op::GetBill>();
    let asked = request(biller, account);
    let found = world.module.get_bill(&mut ctx, &admitted, asked).await;
    found.unwrap().bill.lookup_id.as_str().to_owned()
}

pub(crate) fn wanted(lookup: &str, amount: Option<i64>, source: &str) -> PrepareBillRequest {
    let mut value = json!({"lookupId": lookup, "source": {"walletId": source}});
    if let Some(amount) = amount {
        value["amount"] = money(amount).write();
    }
    PrepareBillRequest::accept(value).unwrap()
}

pub(crate) async fn send(
    world: &World,
    admitted: &kit_contract::Admitted<op::PrepareBill>,
    request: PrepareBillRequest,
) -> Result<PrepareBillResponse, String> {
    let mut ctx = world.context();
    let answer = world.module.prepare_bill(&mut ctx, admitted, request).await;
    answer.map_err(|e| format!("{e:?}"))
}

pub(crate) async fn prepare(world: &World, lookup: &str) -> Result<PrepareBillResponse, String> {
    let admitted = world.call::<op::PrepareBill>(Caller::Customer);
    send(world, &admitted, wanted(lookup, None, WALLET)).await
}

pub(crate) fn state(world: &World, purchase: &str) -> String {
    world.db.ask(&format!(
        "SELECT concat_ws(' ', state, end_cause, movement_id) FROM payment.purchase \
         WHERE id = '{purchase}'"
    ))
}

pub(crate) fn movement(n: u8) -> String {
    format!("mov_01m8qedc00e0080000000000{n:02}")
}

pub(crate) fn seen(
    prepared: &PrepareBillResponse,
    n: u8,
    amount: i64,
    news: MovementNews,
) -> MovementSeen {
    MovementSeen {
        quote_id: prepared.quote.quote_id,
        movement_id: MovementId::parse(&movement(n)).unwrap(),
        movement_type: prepared.quote.movement_type.as_str().to_owned(),
        amount: money(amount),
        source_party: None,
        news,
    }
}

pub(crate) async fn told(world: &World, seen: MovementSeen) {
    let mut ctx = world.context();
    world.module.movement_event(&mut ctx, seen).await.unwrap();
}

fn alerts(world: &World) -> usize {
    world.stub.set(|s| s.alerts.len())
}

// Verifies: PMT-020, PMT-021.
#[tokio::test]
async fn only_the_checked_amount_of_an_own_source_is_prepared() {
    let (world, id) = world().await;
    let lookup = looked(&world, &id, "12345678", 500).await;
    let limited = |m| {
        refused(PaymentError::AmountNotAllowed {
            minimum: Some(money(m)),
            maximum: Some(money(500)),
        })
    };
    for amount in [499, 501] {
        let admitted = world.call::<op::PrepareBill>(Caller::Customer);
        let answer = send(&world, &admitted, wanted(&lookup, Some(amount), WALLET)).await;
        assert_eq!(answer.unwrap_err(), limited(500));
    }
    let admitted = world.call::<op::PrepareBill>(Caller::Customer);
    let other = "wal_01m8qedc00e008000000000009";
    assert!(
        send(&world, &admitted, wanted(&lookup, None, other))
            .await
            .is_err()
    );
    assert_eq!(world.db.ask("SELECT count(*) FROM payment.purchase"), "0");

    let key = world.key();
    let admitted = World::keyed::<op::PrepareBill>(Caller::Customer, key.clone(), false);
    let first = send(&world, &admitted, wanted(&lookup, None, WALLET))
        .await
        .unwrap();
    assert_eq!(first.quote.amount, money(500));
    assert_eq!(state(&world, first.purchase_id.as_str()), "prepared");
    // The same request again is the same purchase and quote.
    let admitted = World::keyed::<op::PrepareBill>(Caller::Customer, key, false);
    let again = send(&world, &admitted, wanted(&lookup, None, WALLET))
        .await
        .unwrap();
    assert_eq!(again.purchase_id, first.purchase_id);
    assert_eq!(again.quote.quote_id, first.quote.quote_id);
    assert_eq!(world.db.ask("SELECT count(*) FROM payment.purchase"), "1");
    // Verifies: PMT-001. The purchase keeps the version of the catalogue it was made with (I).
    let version = "SELECT catalogue_version FROM payment.purchase";
    assert_eq!(world.db.ask(version), "1");
}

// Verifies: PMT-014, PMT-022.
// Example: PMT-014/a.
#[tokio::test]
async fn an_old_or_changed_check_prepares_nothing() {
    let (world, id) = world().await;
    let lookup = looked(&world, &id, "12345678", 500).await;
    let expired = refused(PaymentError::BillCheckExpired);
    // The amount changed at the biller between the check and the payment.
    let changed = bill("12345678", Some("n12345678"), 900);
    set_bill(&world, "12345678", BillFound::Due(changed));
    assert_eq!(prepare(&world, &lookup).await.unwrap_err(), expired);
    set_bill(&world, "12345678", BillFound::NothingDue);
    let paid = prepare(&world, &lookup).await.unwrap_err();
    assert_eq!(paid, refused(PaymentError::NothingToPay));
    world.age(
        "payment.bill_lookup",
        "UPDATE payment.bill_lookup SET checked_at = checked_at - interval '2 hours', \
         expires_at = expires_at - interval '2 hours'",
    );
    assert_eq!(prepare(&world, &lookup).await.unwrap_err(), expired);
    // A check of another person is no check at all.
    set_bill(
        &world,
        "87654321",
        BillFound::Due(bill("87654321", None, 70)),
    );
    let theirs = looked_by_another(&world, &id, "87654321").await;
    assert_eq!(prepare(&world, &theirs).await.unwrap_err(), expired);
}

// Verifies: PMT-022.
// Example: PMT-022/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn one_bill_is_paid_once() {
    let (world, id) = world().await;
    let mine = looked(&world, &id, "12345678", 500).await;
    let theirs = looked_by_another(&world, &id, "12345678").await;
    let one = world.call::<op::PrepareBill>(Caller::Customer);
    let two = world.other::<op::PrepareBill>();
    let (one, two) = tokio::join!(
        send(&world, &one, wanted(&mine, None, WALLET)),
        send(&world, &two, wanted(&theirs, None, WALLET))
    );
    assert_eq!(one.is_ok(), two.is_err(), "exactly one");
    let lost = one.as_ref().err().or(two.as_ref().err()).unwrap();
    assert_eq!(*lost, refused(PaymentError::AlreadyBeingPaid));
    assert_eq!(world.db.ask("SELECT count(*) FROM payment.purchase"), "1");
    // Paid: neither the same check nor a new one can pay it again.
    let won = one.or(two).unwrap();
    told(&world, seen(&won, 1, 500, MovementNews::Completed)).await;
    for lookup in [&mine, &theirs] {
        let admitted = world.call::<op::PrepareBill>(Caller::Customer);
        let answer = send(&world, &admitted, wanted(lookup, None, WALLET)).await;
        assert!(answer.is_err());
    }
    let new = looked(&world, &id, "12345678", 500).await;
    let again = prepare(&world, &new).await.unwrap_err();
    assert_eq!(again, refused(PaymentError::NothingToPay));
}

#[tokio::test]
async fn a_quote_that_is_not_the_asked_one_holds_nothing() {
    // Verifies: PMT-020 (I).
    let (world, id) = world().await;
    let lookup = looked(&world, &id, "12345678", 500).await;
    let twists: [fn(&mut payments::Quoted); 6] = [
        |q| q.quote.amount = money(1),
        |q| q.quote.total = money(499),
        // More leaves the wallet than the charges say.
        |q| q.quote.total = money(501),
        // Nor where the charge is one of the receiver.
        |q| {
            let mut value = q.quote.write();
            value["total"] = money(501).write();
            value["charges"] =
                json!([{"code": "fee", "payer": "receiver", "amount": money(1).write()}]);
            q.quote = payments::PaymentQuote::accept(value).unwrap();
        },
        |q| q.quote.received = money(501),
        |q| q.biller_id = "bil_01m8qedc00e008000000000009".to_owned(),
    ];
    for twist in twists {
        world.stub.set(|s| s.twist = Some(twist));
        assert!(prepare(&world, &lookup).await.is_err());
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM payment.purchase"), "0");
}

// Verifies: PMT-022, PMT-024.
#[tokio::test]
async fn the_database_refuses_a_second_payment_and_a_made_up_outcome() {
    let (world, id) = world().await;
    let lookup = looked(&world, &id, "12345678", 500).await;
    let first = prepare(&world, &lookup).await.unwrap();
    let held = first.purchase_id.as_str();
    let copy = "INSERT INTO payment.purchase (id, party_id, kind, biller_id, lookup_id, \
        returns_token, returns_receipt, target_ref, target_hash, target_masked, bill_key, \
        numbered, partial, amount, currency, quote_id, quote_expires_at) \
        SELECT gen_random_uuid(), party_id, kind, biller_id, lookup_id, returns_token, \
        returns_receipt, target_ref, target_hash, target_masked, bill_key, numbered, partial, \
        amount, currency, 'qte_01m8qedc00e008000000009999', quote_expires_at \
        FROM payment.purchase";
    assert!(world.by_hand(copy).is_err());
    for statement in [
        "UPDATE payment.purchase SET state = 'succeeded', paid_at = now()",
        "UPDATE payment.purchase SET amount = 1",
        "UPDATE payment.purchase SET state = 'abandoned'",
        "DELETE FROM payment.purchase",
        "INSERT INTO payment.token (purchase_id) SELECT id FROM payment.purchase",
    ] {
        assert!(world.by_hand(statement).is_err(), "{statement}");
    }
    assert_eq!(state(&world, held), "prepared");
}

// Verifies: PMT-023, PMT-024 (F).
#[tokio::test]
async fn a_purchase_follows_its_movement_and_nothing_else() {
    let (world, id) = world().await;
    let lookup = looked(&world, &id, "12345678", 500).await;
    let prepared = prepare(&world, &lookup).await.unwrap();
    let held = prepared.purchase_id.as_str();
    // Of another amount, party or type: refused and told to staff.
    told(&world, seen(&prepared, 1, 499, MovementNews::Completed)).await;
    let mut foreign = seen(&prepared, 1, 500, MovementNews::Completed);
    foreign.source_party = Some("pty_01m8qedc00e008000000000099".to_owned());
    told(&world, foreign).await;
    let mut unknown = seen(&prepared, 1, 500, MovementNews::Completed);
    unknown.quote_id = QuoteId::parse("qte_01m8qedc00e008000000009999").unwrap();
    told(&world, unknown).await;
    assert_eq!(state(&world, held), "prepared");
    assert_eq!(alerts(&world), 2);
    // Started is not an outcome: it stays submitted, however long.
    told(&world, seen(&prepared, 1, 500, MovementNews::Started)).await;
    told(&world, seen(&prepared, 2, 500, MovementNews::Completed)).await;
    assert_eq!(state(&world, held), format!("submitted {}", movement(1)));
    told(&world, seen(&prepared, 1, 500, MovementNews::Failed)).await;
    told(&world, seen(&prepared, 1, 500, MovementNews::Failed)).await;
    let failed = format!("failed failed {}", movement(1));
    assert_eq!(state(&world, held), failed);
    let before = alerts(&world);
    told(&world, seen(&prepared, 1, 500, MovementNews::Completed)).await;
    assert_eq!(state(&world, held), failed);
    assert_eq!(alerts(&world), before + 1);
}

/// Lets every quote end.
pub(crate) fn end_quotes(world: &World) {
    world.age(
        "payment.purchase",
        "UPDATE payment.purchase SET quote_expires_at = now() - interval '1 minute'",
    );
}

// Verifies: PMT-024 (C).
#[tokio::test]
async fn a_lost_event_is_caught_up_and_nothing_is_given_up_too_early() {
    let (world, id) = world().await;
    let lookup = looked(&world, &id, "12345678", 500).await;
    let prepared = prepare(&world, &lookup).await.unwrap();
    let held = prepared.purchase_id.as_str();
    let mut ctx = world.context();
    assert_eq!(
        world.module.settle_purchases(&mut ctx, 10).await.unwrap(),
        0
    );
    end_quotes(&world);
    let quote = prepared.quote.quote_id.to_string();
    let open = Standing {
        movement: None,
        may_follow: true,
    };
    world.stub.set(|s| s.standing.insert(quote.clone(), open));
    world.module.settle_purchases(&mut ctx, 10).await.unwrap();
    assert_eq!(state(&world, held), "prepared");
    let done = Standing {
        movement: Some((movement(1), MovementNews::Completed)),
        may_follow: false,
    };
    world.stub.set(|s| s.standing.insert(quote.clone(), done));
    world.module.settle_purchases(&mut ctx, 10).await.unwrap();
    assert_eq!(state(&world, held), format!("succeeded {}", movement(1)));
    // A quote that ended without a movement frees the bill for another payment.
    let other = looked(&world, &id, "87654321", 70).await;
    let first = prepare(&world, &other).await.unwrap();
    end_quotes(&world);
    let second = looked(&world, &id, "87654321", 70).await;
    let next = prepare(&world, &second).await.unwrap();
    assert_eq!(state(&world, first.purchase_id.as_str()), "abandoned");
    assert_eq!(state(&world, next.purchase_id.as_str()), "prepared");
}

async fn listed(world: &World, caller: Caller, value: Value) -> Result<usize, String> {
    let mut ctx = world.context();
    let admitted = world.call::<op::ListPurchases>(caller);
    let request = ListPurchasesRequest::accept(value).unwrap();
    let answer = world
        .module
        .list_purchases(&mut ctx, &admitted, request)
        .await;
    answer
        .map(|a| a.purchases.len())
        .map_err(|e| format!("{e:?}"))
}

// Verifies: PMT-006, PMT-025 (I).
#[tokio::test]
async fn failures_mark_a_biller_and_only_the_owner_sees_the_purchases() {
    let (world, id) = world().await;
    world.stub.rules.lock().unwrap().minimum_sample = 5;
    world.stub.rules.lock().unwrap().failure_share = 50;
    for (n, news) in [
        (1, MovementNews::Failed),
        (2, MovementNews::Failed),
        (3, MovementNews::Failed),
        (4, MovementNews::Completed),
        (5, MovementNews::Completed),
        (6, MovementNews::Refused),
    ] {
        let account = format!("1000000{n}");
        let lookup = looked(&world, &id, &account, 500).await;
        let prepared = prepare(&world, &lookup).await.unwrap();
        told(&world, seen(&prepared, n, 500, news)).await;
    }
    assert_eq!(
        listed(&world, Caller::Customer, json!({})).await.unwrap(),
        6
    );
    assert_eq!(
        listed(&world, Caller::Customer, json!({"pageSize": 3}))
            .await
            .unwrap(),
        3
    );
    let other = json!({"partyId": "pty_01m8qedc00e008000000000099"});
    assert!(
        listed(&world, Caller::Customer, other.clone())
            .await
            .is_err()
    );
    assert_eq!(listed(&world, Caller::Staff, other).await.unwrap(), 0);
    assert!(listed(&world, Caller::Staff, json!({})).await.is_err());

    let mut ctx = world.context();
    let state = "SELECT state FROM payment.biller";
    // Three of five count: a refusal of this system is not a failure of the biller.
    world.module.measure_billers(&mut ctx).await.unwrap();
    assert_eq!(world.db.ask(state), "disturbed");
    let admitted = world.call::<op::GetBillerStatistics>(Caller::Staff);
    let asked = GetBillerStatisticsRequest::accept(json!({"billerId": id})).unwrap();
    let answer = world
        .module
        .get_biller_statistics(&mut ctx, &admitted, asked);
    let figures = answer.await.unwrap();
    assert_eq!(
        (figures.payments, figures.confirmed, figures.failed),
        (5, 2, 3)
    );
    world.stub.rules.lock().unwrap().failure_share = 90;
    world.module.measure_billers(&mut ctx).await.unwrap();
    assert_eq!(world.db.ask(state), "active");
}

/// Pays the checked bill to the end.
pub(crate) async fn complete(world: &World, lookup: &str, amount: i64) {
    let prepared = prepare(world, lookup).await.unwrap();
    told(world, seen(&prepared, 9, amount, MovementNews::Completed)).await;
}
