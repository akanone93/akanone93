// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements that people fetch or bring, and what they cannot sign.

use kit_contract::{Caller, Wire};
use serde_json::{Value, json};
use settlement::*;

use crate::far::{ACCOUNT_1000, BANK, DAY, at, entry, statement};
use crate::world::{World, admitted};

async fn import(world: &World, key: u32, hash: Option<&str>) -> String {
    let mut request = json!({"source": BANK, "accountId": ACCOUNT_1000, "businessDate": DAY,
        "kind": "SETTLEMENT_STATEMENT_KIND_ACCOUNT_STATEMENT", "reasonCode": "no_connection"});
    if let Some(hash) = hash {
        request["byHand"] = json!({"fileRef": "file-1", "rawHash": hash});
    }
    let request = ImportStatementRequest::accept(request).unwrap();
    let staff = admitted::<op::ImportStatement>(Caller::Staff, key);
    let mut context = world.context();
    let done = world
        .module
        .import_statement(&mut context, &staff, request)
        .await;
    format!("{:?}", done.map(|done| done.statement.origin))
}

fn stored(world: &World) -> String {
    world.ask("SELECT count(*) FROM settlement.statement WHERE complete")
}

// Verifies: STL-051 (S), STL-051 (I).
#[tokio::test]
async fn a_file_acts_only_with_the_signed_hash() {
    let world = World::new().await;
    world.parts.state().far.statements = vec![statement(0, vec![entry(1, "A", 10)])];
    let (true_hash, other) = ("d4".repeat(32), "aa".repeat(32));
    // Another file than the signed one, and a signature that `staff` does not know.
    assert!(import(&world, 1, Some(&other)).await.contains("WLT-1258"));
    world.parts.state().far.signed_by_hand = false;
    assert!(
        import(&world, 2, Some(&true_hash))
            .await
            .contains("WLT-1258")
    );
    assert_eq!(stored(&world), "0");
    world.parts.state().far.signed_by_hand = true;
    assert_eq!(import(&world, 3, Some(&true_hash)).await, "Ok(Hand)");
    let signed = "SELECT first_signer <> second_signer FROM settlement.statement";
    assert_eq!(world.ask(signed), "t");
}

// Verifies: STL-050 (F), STL-052 (I).
#[tokio::test]
async fn a_gap_is_refused_to_the_caller_and_kept_as_an_exception() {
    let world = World::new().await;
    let (mut before, lines) = statement(0, vec![entry(1, "A", 10)]);
    "2026-332".clone_into(&mut before.number);
    "2026-11-28".clone_into(&mut before.business_date);
    before.covers_from = at("2026-11-27T21:00:00.000Z");
    before.covers_to = at("2026-11-28T21:00:00.000Z");
    let wanted = Wanted {
        source: BANK.to_owned(),
        account_id: ACCOUNT_1000.to_owned(),
        kind: "account_statement".to_owned(),
        business_date: "2026-11-28".to_owned(),
        file_ref: None,
    };
    world.parts.state().far.statements = vec![(before, lines)];
    let mut context = world.context();
    let first = world.module.take_statement(&mut context, &wanted).await;
    assert_eq!(first, Ok(()));
    let (mut head, lines) = statement(10, vec![entry(1, "B", 10)]);
    head.before = Some("2026-333".to_owned());
    world.parts.state().far.statements = vec![(head, lines)];
    for key in [1, 1, 2] {
        assert!(import(&world, key, None).await.contains("WLT-1257"));
    }
    assert_eq!(stored(&world), "2");
    let kinds = "SELECT kind, count(*) FROM settlement.exception GROUP BY kind";
    assert_eq!(world.ask(kinds), "balance_break|1");
}

// Verifies: STL-068 (I), STL-082 (S).
#[tokio::test]
async fn a_day_that_is_not_finished_and_a_decision_without_evidence_are_refused() {
    let world = World::new().await;
    let mut context = world.context();
    let compared = world.module.compare(&mut context, BANK, DAY).await;
    assert_eq!(compared, Ok(()));
    let run = world.ask("SELECT id FROM settlement.run WHERE state = 'waiting'");
    let request = json!({"purpose": "SETTLEMENT_PAYMENT_PURPOSE_BOOKING_OF_THE_DAY",
        "runId": run, "reasonCode": "statement"});
    let request = PayCounterpartyRequest::accept(request).unwrap();
    let staff = admitted::<op::PayCounterparty>(Caller::Staff, 1);
    let booked = world
        .module
        .pay_counterparty(&mut context, &staff, request)
        .await;
    assert!(format!("{booked:?}").contains("WLT-1250"));

    world.parts.state().far.statements = vec![statement(0, vec![entry(1, "", 10)])];
    let compared = world.module.compare(&mut context, BANK, DAY).await;
    assert_eq!(compared, Ok(()));
    let id = world.ask("SELECT id FROM settlement.exception");
    let request: Value = json!({"exceptionId": id, "resolution": "adjustment", "evidence": [],
        "reasonCode": "checked"});
    let request = ResolveExceptionRequest::accept(request).unwrap();
    let staff = admitted::<op::ResolveException>(Caller::Staff, 2);
    let ended = world
        .module
        .resolve_exception(&mut context, &staff, request)
        .await;
    assert!(format!("{ended:?}").contains("WLT-1260"));
    assert_eq!(world.ask("SELECT state FROM settlement.exception"), "open");
    assert!(world.parts.state().far.posted.is_empty());
}
