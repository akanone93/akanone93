// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The guarantor: what is shown, who may answer, when, and what a loan needs.

use std::sync::Arc;

use jiff::civil::date;
use kit_contract::Approval;
use kit_ids::LoanId;
use lending::ports::Moved;
use lending::product::GuarantorNeed;
use serde_json::{Value, json};

use crate::fakes::OTHER;
use crate::world::{Answer, World, app, customer};

const NO: &str = "WLT-1965";

/// An offered application of the person, of a product that needs a guarantor.
async fn needing() -> World {
    let world = World::staged("").await;
    world
        .outside
        .change_terms(|t| t.products[0].guarantor = GuarantorNeed::Required);
    world.offered(1, "true");
    world.by_the_owner("UPDATE lending.offer SET needs_guarantor = true");
    world
}

/// The preview of the borrower and the code.
async fn invite(world: &World) -> (String, Value) {
    let view = world.call("GetGuarantee", json!({"applicationId": app(1)}));
    let view = view.await.unwrap();
    let asked = json!({"applicationId": app(1)});
    let made = world.call("InviteGuarantor", asked).await.unwrap();
    (made["code"].as_str().unwrap().to_owned(), view)
}

/// A call of the other person.
async fn other(world: &World, name: &str, request: Value) -> Answer {
    let ask = customer(name).another();
    let ask = if name == "AnswerGuarantee" {
        ask.showing(&[Approval::Approve])
    } else {
        ask
    };
    world.call_as(ask, name, request).await
}

async fn look(world: &World, code: &str) -> Answer {
    other(world, "GetGuarantee", json!({"code": code})).await
}

async fn answer(world: &World, code: &str, accept: bool, hash: &Value) -> Answer {
    let mut request = json!({"code": code, "accept": accept});
    if !hash.is_null() {
        request["versionHash"] = hash.clone();
    }
    other(world, "AnswerGuarantee", request).await
}

/// Opens both documents and lets the waiting time pass.
async fn ready(world: &World, code: &str) -> Value {
    for document in ["contract", "guarantee"] {
        let request = json!({"code": code, "openDocument": document});
        other(world, "GetGuarantee", request).await.unwrap();
    }
    world.by_the_owner("UPDATE lending.guarantee SET viewed_at = now() - interval '25 hours'");
    look(world, code).await.unwrap()["versionHash"].clone()
}

fn acceptance() -> Value {
    json!({"applicationId": app(1), "contractHash": "0".repeat(64),
        "amount": {"currencyCode": "XAF", "minorUnits": "100000"}})
}

async fn borrow(world: &World) -> Answer {
    let ask = customer("AcceptOffer").showing(&[Approval::Approve]);
    world.call_as(ask, "AcceptOffer", acceptance()).await
}

/// An accepted loan; with the payout sent, or as a stop before its start would leave it.
async fn borrowed(world: &World, sent: bool) -> LoanId {
    world.outside.get().answers = sent;
    let loan = borrow(world).await.unwrap()["loanId"].clone();
    world.outside.get().answers = true;
    if !sent {
        world.by_the_owner("UPDATE lending.loan SET state = 'accepted'");
        world.outside.get().sent.clear();
        world.outside.get().movements.clear();
    }
    LoanId::parse(loan.as_str().unwrap()).unwrap()
}

fn state(world: &World) -> String {
    world.db.ask(
        "SELECT coalesce(string_agg(g.state, ',' ORDER BY g.state), '') FROM lending.guarantee AS g",
    )
}

// Verifies: LND-104, LND-105.
// Example: LND-104/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_guarantor_sees_one_version_and_accepts_exactly_it() {
    let world = needing().await;
    assert_eq!(borrow(&world).await, Err(NO.to_owned()));
    let asked = json!({"applicationId": app(1)});
    let early = world.call("InviteGuarantor", asked).await;
    assert_eq!(early, Err("WLT-1957".to_owned()));
    let (code, preview) = invite(&world).await;
    assert_eq!(borrow(&world).await, Err(NO.to_owned()));
    // The borrower's own code.
    let own = world.call("GetGuarantee", json!({"code": code})).await;
    assert_eq!(own, Err(NO.to_owned()));
    let view = look(&world, &code).await.unwrap();
    let mut fields: Vec<_> = view.as_object().unwrap().keys().cloned().collect();
    fields.sort();
    let allowed = [
        "acceptFrom",
        "amount",
        "askedWhenCode",
        "borrowerName",
        "documents",
        "guaranteeId",
        "instalments",
        "mostOwed",
        "stateCode",
        "totalToPay",
        "versionHash",
        "withdrawCode",
        "yearlyCost",
    ];
    assert_eq!(fields, allowed);
    for same in ["versionHash", "mostOwed", "instalments", "totalToPay"] {
        assert_eq!(view[same], preview[same], "{same}");
    }
    assert_eq!(view["mostOwed"]["minorUnits"], "102000");
    let hash = view["versionHash"].clone();
    // Before the documents and the waiting time, over another version, over no version.
    let soon = answer(&world, &code, true, &hash).await;
    assert_eq!(soon, Err("WLT-1957".to_owned()));
    let kept = "SELECT count(*) FROM lending.guarantee WHERE state = 'accepted'";
    let by_hand = world
        .by_the_module("UPDATE lending.guarantee SET state = 'accepted' WHERE state = 'invited'");
    assert!(by_hand.contains("cannot be accepted yet"), "{by_hand}");
    assert_eq!(ready(&world, &code).await, hash);
    for wrong in [json!("1".repeat(64)), Value::Null] {
        let refused = answer(&world, &code, true, &wrong).await;
        assert_eq!(refused, Err("WLT-1958".to_owned()));
    }
    assert_eq!(world.db.ask(kept), "0");
    assert_eq!(
        answer(&world, &code, true, &hash).await.unwrap()["accepted"],
        true
    );
    assert!(
        world
            .outside
            .get()
            .delivered
            .contains(&"guarantee-1".to_owned())
    );
    let released = world.by_the_module("UPDATE lending.guarantee SET state = 'released'");
    assert!(released.contains("no such change"), "{released}");
    // The guarantor is no longer of standing when the borrower accepts.
    world.outside.change_facts(OTHER, |f| f.active = false);
    assert_eq!(borrow(&world).await, Err(NO.to_owned()));
    world.outside.change_facts(OTHER, |f| f.active = true);
    borrow(&world).await.unwrap();
    assert_eq!(state(&world), "accepted");
    let plain = "SELECT count(*) FROM lending.guarantee WHERE code_hash LIKE '%' || ";
    assert_eq!(world.db.ask(&format!("{plain}'{code}' || '%'")), "0");
    let asked = "SELECT count(*) FROM lending.request WHERE answer LIKE '%' || ";
    assert_eq!(world.db.ask(&format!("{asked}'{code}' || '%'")), "0");
}

// Verifies: LND-104.
#[tokio::test(flavor = "multi_thread")]
async fn every_code_that_does_not_serve_gets_the_same_answer_and_tries_end() {
    let world = needing().await;
    let (code, _) = invite(&world).await;
    world.outside.change_facts(OTHER, |f| f.age = Some(17));
    assert_eq!(look(&world, &code).await, Err(NO.to_owned()), "a minor");
    assert_eq!(
        answer(&world, &code, true, &Value::Null).await,
        Err(NO.to_owned())
    );
    world.outside.change_facts(OTHER, |f| f.age = Some(40));
    let third = "pty_01jv000000e00800000000000m";
    world.by_the_owner(&format!(
        "UPDATE lending.guarantee SET guarantor_party_id = '{third}'"
    ));
    assert_eq!(
        look(&world, &code).await,
        Err(NO.to_owned()),
        "a second person"
    );
    world.by_the_owner("UPDATE lending.guarantee SET guarantor_party_id = NULL");
    world.by_the_owner("UPDATE lending.offer SET valid_until = now() - interval '1 second'");
    assert_eq!(look(&world, &code).await, Err(NO.to_owned()), "ended");
    world.by_the_owner("UPDATE lending.offer SET valid_until = now() + interval '1 day'");
    assert_eq!(look(&world, "0000000000000000").await, Err(NO.to_owned()));
    // Five refused tries: the right code gets the same answer now, and nobody is bound.
    assert_eq!(world.count("lending.code_try"), 5);
    assert_eq!(look(&world, &code).await, Err(NO.to_owned()));
    let bound = "SELECT count(*) FROM lending.guarantee WHERE guarantor_party_id IS NOT NULL";
    assert_eq!(world.db.ask(bound), "0");
}

// Verifies: LND-104.
#[tokio::test(flavor = "multi_thread")]
async fn a_guarantor_withdraws_until_the_payout_is_sent_and_not_after() {
    for sent in [false, true] {
        let world = needing().await;
        let (code, _) = invite(&world).await;
        look(&world, &code).await.unwrap();
        let hash = ready(&world, &code).await;
        answer(&world, &code, true, &hash).await.unwrap();
        world.outside.get().next = Moved::Pending;
        let loan = borrowed(&world, sent).await;
        let done = answer(&world, &code, false, &Value::Null).await;
        let loan_state = world.db.ask("SELECT state FROM lending.loan");
        if sent {
            assert_eq!(done, Err("WLT-0006".to_owned()));
            assert_eq!((&*state(&world), &*loan_state), ("accepted", "disbursing"));
        } else {
            done.unwrap();
            assert_eq!((&*state(&world), &*loan_state), ("released", "cancelled"));
            let mut context = world.context();
            world
                .module
                .follow_payout(&mut context, loan)
                .await
                .unwrap();
            assert!(world.outside.get().sent.is_empty());
        }
    }
}

// Verifies: LND-104.
#[tokio::test(flavor = "multi_thread")]
async fn a_withdrawal_at_the_moment_of_the_payout_has_one_winner() {
    let world = Arc::new(needing().await);
    let (code, _) = invite(&world).await;
    look(&world, &code).await.unwrap();
    let hash = ready(&world, &code).await;
    answer(&world, &code, true, &hash).await.unwrap();
    world.outside.get().next = Moved::Pending;
    let loan = borrowed(&world, false).await;
    world.outside.get().next = crate::fakes::completed(date(2026, 12, 1));
    let paying = Arc::clone(&world);
    let mut payout = tokio::task::JoinSet::new();
    payout.spawn(async move {
        let mut context = paying.context();
        paying.module.follow_payout(&mut context, loan).await
    });
    let withdrawn = answer(&world, &code, false, &Value::Null).await;
    payout.join_next().await.unwrap().unwrap().unwrap();
    let loan_state = world.db.ask("SELECT state FROM lending.loan");
    let sent = world.outside.get().sent.len();
    match withdrawn {
        Ok(_) => assert_eq!((&*loan_state, sent), ("cancelled", 0)),
        Err(code) => assert_eq!((&*code, &*loan_state, sent), ("WLT-0006", "active", 1)),
    }
}

// Verifies: LND-104.
#[tokio::test(flavor = "multi_thread")]
async fn a_declined_or_withdrawn_offer_takes_the_guarantee_with_it() {
    let world = needing().await;
    let (code, _) = invite(&world).await;
    let none = Value::Null;
    assert_eq!(
        answer(&world, &code, false, &none).await.unwrap(),
        json!({})
    );
    assert_eq!(look(&world, &code).await, Err(NO.to_owned()));
    let (code, _) = invite(&world).await;
    look(&world, &code).await.unwrap();
    let hash = ready(&world, &code).await;
    answer(&world, &code, true, &hash).await.unwrap();
    // Before any loan: the offer ends, and nothing can be accepted.
    answer(&world, &code, false, &none).await.unwrap();
    assert_eq!(state(&world), "declined,released");
    assert_eq!(world.column(1, "state"), "expired");
    assert!(borrow(&world).await.is_err());
    assert_eq!(world.count("lending.loan"), 0);
}

// Verifies: LND-105.
#[tokio::test(flavor = "multi_thread")]
async fn the_guarantor_is_told_of_arrears_each_class_and_the_end() {
    let world = needing().await;
    let (code, _) = invite(&world).await;
    look(&world, &code).await.unwrap();
    let hash = ready(&world, &code).await;
    answer(&world, &code, true, &hash).await.unwrap();
    borrow(&world).await.unwrap();
    let paid = |what: &str| world.as_module(&format!("UPDATE lending.loan SET {what}"));
    world.by_the_owner(
        "UPDATE lending.loan SET state = 'active', disbursed_on = '2026-12-01', \
         movement_id = 'mov_01m8qedc00e008000000000001'",
    );
    paid("state = 'overdue', arrears_class = 'late_1_30'");
    paid("arrears_class = 'late_31_60'");
    paid("arrears_class = 'late_31_60'");
    paid("state = 'active'");
    paid("state = 'overdue', arrears_class = 'late_1_30'");
    paid("state = 'cancelled'");
    let mut context = world.context();
    world.module.tidy(&mut context).await.unwrap();
    world.module.tidy(&mut context).await.unwrap();
    let told = "SELECT string_agg(code, ',' ORDER BY id) FROM lending.guarantee_notice WHERE sent";
    assert_eq!(world.db.ask(told), "overdue,late_31_60,closed");
    let events =
        "SELECT count(*) FROM lending.kit_outbox WHERE kind = 'lending.guarantorNotice.v1'";
    assert_eq!(world.db.ask(events), "3");
    assert_eq!(state(&world), "released");
}

// Verifies: LND-104.
#[tokio::test(flavor = "multi_thread")]
async fn a_longer_or_dearer_schedule_frees_the_guarantor_and_a_smaller_one_does_not() {
    let world = needing().await;
    let (code, _) = invite(&world).await;
    look(&world, &code).await.unwrap();
    let hash = ready(&world, &code).await;
    answer(&world, &code, true, &hash).await.unwrap();
    borrow(&world).await.unwrap();
    world.by_the_owner(
        "UPDATE lending.loan SET state = 'active', disbursed_on = '2026-12-01', \
         movement_id = 'mov_01m8qedc00e008000000000001'",
    );
    let renew = |due: &str, interest: u32| {
        world.as_module(&format!(
            "INSERT INTO lending.reschedule (loan_id, version, cause, rows, replaced) \
             SELECT id, 2, 'prepayment', '[{{\"due\":\"{due}\",\"principal\":100000,\
             \"interest\":{interest},\"fees\":0}}]', '[]' FROM lending.loan"
        ));
    };
    renew("2026-12-31", 500);
    assert_eq!(state(&world), "accepted");
    renew("2027-03-31", 500);
    assert_eq!(state(&world), "released");
}
