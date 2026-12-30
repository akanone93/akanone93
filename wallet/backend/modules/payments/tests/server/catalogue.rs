// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The catalogue: import, documents, search and states.

use std::sync::atomic::Ordering;

use kit_contract::{Caller, Code, PersonalText, Wire};
use payments::{
    ListBillersRequest, ListProductsRequest, PaymentApi, PaymentBillerSource, PaymentBillerState,
    PaymentError, SetBillerStateRequest, check_biller, op,
};
use serde_json::json;

use crate::stubs::{biller, money};
use crate::world::World;

/// Makes the last import old, so that the next one is due.
fn next_day(world: &World) {
    world.age(
        "payment.catalogue",
        "UPDATE payment.catalogue SET imported_at = imported_at - interval '2 days'",
    );
}

async fn import(world: &World) -> bool {
    let mut ctx = world.context();
    world.module.refresh_catalogue(&mut ctx).await.unwrap()
}

async fn list(world: &World, caller: Caller, query: Option<&str>) -> Vec<(String, String)> {
    let mut ctx = world.context();
    let request = ListBillersRequest {
        query: query.map(|q| PersonalText::accept(json!(q)).unwrap()),
        category: None,
        region: None,
        kind: None,
        page_size: Some(100),
        page_token: None,
    };
    let admitted = world.call::<op::ListBillers>(caller);
    let answer = world
        .module
        .list_billers(&mut ctx, &admitted, request)
        .await;
    let named = |b: payments::PaymentBiller| (b.biller_id.to_string(), b.state.code().to_owned());
    answer.unwrap().billers.into_iter().map(named).collect()
}

fn count(world: &World, state: &str) -> usize {
    let asked = format!("SELECT count(*) FROM payment.biller WHERE state = '{state}'");
    world.db.ask(&asked).parse().unwrap()
}

// Verifies: PMT-001, PMT-002.
// Example: PMT-002/a (C).
#[tokio::test]
async fn an_import_that_would_stop_too_many_billers_changes_nothing() {
    let world = World::new().await;
    let many: Vec<_> = (0..200)
        .map(|n| biller(&format!("b{n}"), "Water"))
        .collect();
    world.stub.set(|s| s.billers = many.clone());
    assert!(import(&world).await);
    assert!(!import(&world).await, "not due again");
    next_day(&world);
    world.stub.set(|s| s.billers.truncate(150));
    assert!(!import(&world).await);
    assert_eq!(count(&world, "active"), 200);
    assert_eq!(
        world.stub.set(|s| s.alerts.clone()),
        ["catalogue_import_removes_too_many"]
    );
    world
        .stub
        .set(|s| s.billers = many.get(..180).unwrap().to_vec());
    assert!(import(&world).await, "exactly the bound is allowed");
    assert_eq!(
        (count(&world, "active"), count(&world, "stopped")),
        (180, 20)
    );
    assert_eq!(
        world.db.ask("SELECT max(version) FROM payment.catalogue"),
        "2"
    );
    // A list without any biller of a connector, and an empty one.
    next_day(&world);
    world.stub.set(|s| s.billers.clear());
    world.stub.set(|s| s.own = vec![biller("own", "Town Hall")]);
    assert!(!import(&world).await);
    world.stub.set(|s| s.own.clear());
    assert!(!import(&world).await);
    assert_eq!(count(&world, "active"), 180);
}

// Verifies: PMT-002, PMT-003 (F).
#[tokio::test]
async fn a_faulty_or_missing_list_keeps_the_version() {
    let world = World::new().await;
    world.stub.set(|s| s.billers = vec![biller("a", "Water")]);
    assert!(import(&world).await);
    next_day(&world);
    let mut twice = biller("b", "Power");
    let mut other = biller("c", "Gas");
    twice.shown.ussd_code = Some(Code::parse("123").unwrap());
    other.shown.ussd_code = Some(Code::parse("123").unwrap());
    for bad in [
        vec![biller("a", "Water"), biller("b", "Pay at www.example.com")],
        vec![biller("a", "Water"), biller("a", "Water again")],
        vec![biller("a", "Water"), twice, other],
        vec![biller("a", "Water"), biller("b b", "Power")],
    ] {
        world.stub.set(|s| s.billers = bad);
        assert!(!import(&world).await);
    }
    world.stub.down.store(true, Ordering::Relaxed);
    assert!(!import(&world).await);
    assert_eq!(world.db.ask("SELECT count(*) FROM payment.biller"), "1");
    assert_eq!(world.stub.set(|s| s.alerts.len()), 5);
}

// Verifies: PMT-003 (U).
#[test]
fn a_document_has_every_language_and_known_rules() {
    let languages = ["en".to_owned(), "am".to_owned()];
    let source = PaymentBillerSource::Institution;
    let doc = biller("town", "Town Hall");
    assert_eq!(check_biller(&doc, source, &languages), Err("language"));
    let one = ["en".to_owned()];
    assert_eq!(check_biller(&doc, source, &one), Ok(()));
    let mut wrong = doc.clone();
    wrong.shown.fields[0].min_length = 13;
    assert_eq!(check_biller(&wrong, source, &one), Err("length"));
    let mut wrong = doc.clone();
    wrong.shown.fields[0].identifies = false;
    assert_eq!(check_biller(&wrong, source, &one), Err("identifies"));
    let mut wrong = doc.clone();
    wrong.shown.fields[0].check_rule = payments::PaymentCheckRule::Choices;
    assert_eq!(check_biller(&wrong, source, &one), Err("check_rule"));
    let mut wrong = doc;
    wrong.shown.amount_rule.minimum = Some(money(-1));
    assert_eq!(check_biller(&wrong, source, &one), Err("amount_rule"));
}

// Verifies: PMT-004, PMT-005 (I).
#[tokio::test]
async fn billers_are_searched_and_a_stopped_one_is_not_offered() {
    let world = World::new().await;
    let billers = vec![biller("a", "Water Office"), biller("b", "Power Company")];
    world.stub.set(|s| s.billers = billers.clone());
    world.stub.set(|s| s.own = vec![biller("own", "Town Hall")]);
    assert!(import(&world).await);
    let all = list(&world, Caller::Customer, None).await;
    assert_eq!(all.len(), 3);
    let water = list(&world, Caller::Customer, Some("watre")).await;
    assert_eq!(water.len(), 1);
    let (water, _) = water.first().unwrap().clone();
    stop(&world, &water, PaymentBillerState::Stopped).await;
    assert_eq!(list(&world, Caller::Customer, None).await.len(), 2);
    assert_eq!(list(&world, Caller::Staff, None).await.len(), 3);
    let mut ctx = world.context();
    let request = ListProductsRequest {
        biller_id: water.parse().unwrap(),
    };
    let admitted = world.call::<op::ListProducts>(Caller::Customer);
    let refused = world
        .module
        .list_products(&mut ctx, &admitted, request)
        .await;
    let wanted = kit_contract::Refusal::Module(PaymentError::BillerNotAvailable);
    assert_eq!(format!("{:?}", refused.unwrap_err()), format!("{wanted:?}"));
    // Staff stopped it, so the next import does not bring it back.
    next_day(&world);
    assert!(import(&world).await);
    assert_eq!(count(&world, "stopped"), 1);
}

pub(crate) async fn stop(world: &World, biller: &str, state: PaymentBillerState) {
    let mut ctx = world.context();
    let request = SetBillerStateRequest {
        biller_id: biller.parse().unwrap(),
        state,
        reason: Code::parse("outage").unwrap(),
    };
    let admitted = world.call::<op::SetBillerState>(Caller::Staff);
    ctx.transaction_boxed(kit_db::Cause::operation("payment.SetBillerState"), |tx| {
        let (admitted, request) = (&admitted, request.clone());
        Box::pin(async move {
            let done = world.module.set_biller_state(tx, admitted, request).await;
            done.unwrap();
            Ok::<_, kit_db::DbError>(())
        })
    })
    .await
    .unwrap();
}

// Verifies: PMT-002, PMT-005 (I).
#[tokio::test]
async fn the_database_holds_the_states_of_a_biller() {
    let world = World::new().await;
    world.stub.set(|s| s.billers = vec![biller("a", "Water")]);
    assert!(import(&world).await);
    let set = |state: &str, by: &str| {
        world.by_hand(&format!(
            "UPDATE payment.biller SET state = '{state}', state_set_by = {by}"
        ))
    };
    assert!(set("disturbed", "'catalogue'").is_err());
    assert!(set("disturbed", "NULL").is_err());
    set("stopped", "'staff'").unwrap();
    assert!(set("active", "'catalogue'").is_err());
    assert!(set("stopped", "'catalogue'").is_err(), "the author stays");
    assert!(set("disturbed", "'measurement'").is_err());
    assert!(world.by_hand("DELETE FROM payment.biller").is_err());
}
