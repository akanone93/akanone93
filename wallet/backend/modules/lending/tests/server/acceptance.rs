// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Offer and acceptance: what is refused, one loan for every repeat, and the limits held at
//! the moment of acceptance.

use lending::decision::Verdict;
use serde_json::{Value, json};

use crate::applications::{request, start, submit};
use crate::decisions::decided;
use crate::world::{World, app};

fn open(id: &str) -> Value {
    json!({"applicationId": id})
}

/// The acceptance of the figures that were shown.
pub(crate) fn acceptance(offer: &Value, id: &str) -> Value {
    json!({"applicationId": id, "contractHash": offer["offer"]["contractHash"],
        "amount": offer["offer"]["amount"]})
}

async fn accept(world: &World, request: Value) -> Result<Value, String> {
    let ask = kit_contract::testing::Ask::new(
        crate::world::operation("AcceptOffer"),
        kit_contract::Caller::Customer,
    )
    .unwrap()
    .showing(&[kit_contract::Approval::Approve]);
    world.call_as(ask, "AcceptOffer", request).await
}

/// A decided application whose offer was opened, and that offer.
pub(crate) async fn opened(change: impl FnOnce(&World)) -> (World, Value) {
    let world = decided(change).await;
    let offer = world.call("OpenOffer", open(&app(1))).await.unwrap();
    (world, offer)
}

// Verifies: LND-033, LND-034, LND-035, LND-036.
// Example: LND-035/a.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_opened_contract_is_accepted_and_once() {
    let world = decided(|_| {}).await;
    let unopened = world.call("GetApplication", open(&app(1))).await.unwrap();
    assert_eq!(
        accept(&world, acceptance(&unopened, &app(1)))
            .await
            .unwrap_err(),
        "WLT-1957"
    );
    let offer = world.call("OpenOffer", open(&app(1))).await.unwrap();
    let mut other = acceptance(&offer, &app(1));
    other["contractHash"] = json!("0".repeat(64));
    let mut more = acceptance(&offer, &app(1));
    more["amount"]["minorUnits"] = json!("100001");
    for changed in [other, more] {
        assert_eq!(accept(&world, changed).await.unwrap_err(), "WLT-1958");
    }
    assert_eq!(
        accept(&world, acceptance(&offer, &app(2)))
            .await
            .unwrap_err(),
        "WLT-0004"
    );
    let same = acceptance(&offer, &app(1));
    let (one, two) = tokio::join!(accept(&world, same.clone()), accept(&world, same.clone()));
    assert_eq!(one.unwrap()["loanId"], two.unwrap()["loanId"]);
    assert_eq!(world.count("lending.loan"), 1);
    assert_eq!(world.count("lending.exposure WHERE state = 'loan'"), 1);
    world.module.tidy(&mut world.context()).await.unwrap();
    world.module.tidy(&mut world.context()).await.unwrap();
    assert_eq!(world.outside.get().delivered.len(), 1);
    for statement in [
        "UPDATE lending.loan SET outstanding = 0",
        "UPDATE lending.loan SET principal = 1",
        "UPDATE lending.loan SET state = 'repaid'",
        "UPDATE lending.offer SET void = true",
    ] {
        assert!(!world.by_the_module(statement).is_empty(), "{statement}");
    }
}

// Verifies: LND-032.
// Example: LND-032/a.
#[tokio::test]
async fn an_offer_after_its_end_is_refused_and_expires() {
    let (world, offer) = opened(|_| {}).await;
    world.by_the_owner("UPDATE lending.offer SET valid_until = now() - interval '1 second'");
    assert_eq!(
        accept(&world, acceptance(&offer, &app(1)))
            .await
            .unwrap_err(),
        "WLT-1956"
    );
    assert_eq!(world.column(1, "state"), "expired");
    assert_eq!(world.count("lending.loan"), 0);
}

/// A second application of the person, for another product, decided and opened.
async fn second(world: &World) -> (String, Value) {
    let started = world
        .call("StartApplication", start("second"))
        .await
        .unwrap();
    let id = started["application"]["id"].as_str().unwrap().to_owned();
    world
        .call("SaveStep", request(&id, 100_000, 6))
        .await
        .unwrap();
    for step in [
        json!({"applicationId": id, "step": "LENDING_STEP_ANSWERS", "answers": []}),
        json!({"applicationId": id, "step": "LENDING_STEP_DOCUMENTS", "documentRefs": []}),
    ] {
        world.call("SaveStep", step).await.unwrap();
    }
    world.call("SubmitApplication", submit(&id)).await.unwrap();
    world.module.tidy(&mut world.context()).await.unwrap();
    let offer = world.call("OpenOffer", open(&id)).await.unwrap();
    (id, offer)
}

// Verifies: LND-006, LND-007.
// Example: LND-007/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_offers_together_never_pass_a_limit() {
    let (world, offer) = opened(|_| {}).await;
    let (id, other) = second(&world).await;
    world
        .outside
        .change_terms(|t| t.exposure_limits[0].1 = 150_000);
    let (one, two) = tokio::join!(
        accept(&world, acceptance(&offer, &app(1))),
        accept(&world, acceptance(&other, &id))
    );
    let refused: Vec<_> = [one, two].into_iter().filter_map(Result::err).collect();
    assert_eq!(refused, ["WLT-1953"]);
    assert_eq!(world.count("lending.loan"), 1);
}

// Verifies: LND-022, LND-035.
#[tokio::test]
async fn changed_conditions_refuse_and_decide_again() {
    let (world, offer) = opened(|_| {}).await;
    world.outside.get().owns_target = Some(false);
    assert_eq!(
        accept(&world, acceptance(&offer, &app(1)))
            .await
            .unwrap_err(),
        "WLT-1974"
    );
    assert_eq!(world.count("lending.loan"), 0);
    world.outside.get().owns_target = Some(true);
    world.module.tidy(&mut world.context()).await.unwrap();
    assert_eq!(world.column(1, "state"), "offered");
    assert_eq!(world.count("lending.offer"), 2);
    assert_eq!(world.count("lending.decision"), 2);
    assert_eq!(Verdict::Approve.word(), "approve");
}
