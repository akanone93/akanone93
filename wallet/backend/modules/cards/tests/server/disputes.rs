// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Disputes, top-up and closing.

use core::time::Duration;

use cards::{CardError, OutsideCard};
use kit_contract::Wire;
use serde_json::{Value, json};

use crate::world::{PERSON, WALLET, Who, World, amount, card};

const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";

/// A cleared payment of 500 on card 1.
async fn paid(world: &World) {
    assert_eq!(world.decided("ref-1", "p", 500).await, "approve");
    let clearing = json!({ "clearingRef": "c", "authorisationRef": "p", "cardRef": "ref-1",
        "amount": amount("XAF", 500), "billingAmount": amount("XAF", 500), "lastOfAuthorisation": true });
    world.processor("HandleClearing", clearing).await.unwrap();
}

fn raise() -> Value {
    json!({ "cardId": card(1), "movementId": MOVEMENT, "reason": "not_received",
        "answerCodes": [], "evidenceRefs": [] })
}

async fn result(world: &World, id: &str, position: u32, state: &str) {
    let change = json!({ "disputeRef": format!("ref-{id}"), "position": position.to_string(),
        "state": state });
    world
        .processor("HandleDisputeChange", change)
        .await
        .unwrap();
}

fn kinds(world: &World, id: &str) -> Vec<String> {
    let booked = world.outside.get().booked.clone();
    let mine = booked
        .keys()
        .filter_map(|k| k.strip_prefix(&format!("{id}:")));
    mine.map(str::to_owned).collect()
}

// Verifies: CRD-070.
// Verifies: CRD-071.
// Verifies: CRD-074.
// Example: CRD-070/a.
// Example: CRD-074/a.
#[tokio::test(flavor = "multi_thread")]
async fn one_dispute_for_a_payment_and_one_chargeback() {
    let world = World::seeded().await;
    let early = world.me("RaiseDispute", raise()).await;
    assert_eq!(early.unwrap_err(), "WLT-1913");
    paid(&world).await;
    let (one, two) = tokio::join!(
        world.me("RaiseDispute", raise()),
        world.me("RaiseDispute", raise()),
    );
    assert!(one.is_ok() != two.is_ok(), "{one:?} {two:?}");
    let id = one.or(two).unwrap()["disputeId"]
        .as_str()
        .unwrap()
        .to_owned();
    let again = world.me("RaiseDispute", raise()).await;
    assert_eq!(again.unwrap_err(), "WLT-1914");
    assert_eq!(world.outside.get().filed.len(), 1);
    let stranger = world
        .by(
            Who::Stranger,
            "HandleDisputeChange",
            json!({ "disputeRef": format!("ref-{id}"), "position": "9", "state": "won" }),
        )
        .await;
    assert_eq!(stranger.unwrap_err(), "WLT-0004");
    result(&world, &id, 1, "won").await;
    result(&world, &id, 2, "won").await;
    result(&world, &id, 3, "lost").await;
    world.run_due().await;
    assert_eq!(kinds(&world, &id), ["chargeback"]);
    assert_eq!(world.outside.get().alerts, ["card.disputeResultChanged"]);
    let third = world.me("RaiseDispute", raise()).await;
    assert_eq!(third.unwrap_err(), "WLT-1913");
    for statement in [
        "UPDATE cards.dispute SET chargeback = 'none'",
        "UPDATE cards.dispute SET state = 'lost'",
        "UPDATE cards.dispute SET back = 'done'",
    ] {
        assert!(world.as_module(statement).is_err(), "{statement}");
    }
}

// Verifies: CRD-072.
// Verifies: CRD-073.
#[tokio::test(flavor = "multi_thread")]
async fn a_provisional_credit_is_taken_back_after_notice_even_if_spent() {
    let world = World::seeded().await;
    world.outside.get().provisional = true;
    paid(&world).await;
    let raised = world.me("RaiseDispute", raise()).await.unwrap();
    let id = raised["disputeId"].as_str().unwrap().to_owned();
    assert_eq!(kinds(&world, &id), ["credit"]);
    result(&world, &id, 1, "evidence_needed").await;
    world.after(Duration::from_hours(24 * 18));
    world.run_due().await;
    assert_eq!(world.events("disputeChanged"), "3");
    world.outside.get().balance.insert(WALLET.to_owned(), 0);
    world.after(Duration::from_hours(24 * 21));
    world.run_due().await;
    let state = "SELECT state FROM cards.dispute";
    assert_eq!(world.ask(state), "lost");
    assert_eq!(kinds(&world, &id), ["credit"]);
    world.after(Duration::from_hours(24 * 32));
    world.run_due().await;
    world.run_due().await;
    assert_eq!(kinds(&world, &id), ["back", "credit"]);
}

// Verifies: CRD-075.
// Verifies: CRD-076.
// Example: CRD-075/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_top_up_needs_the_own_card_the_limits_and_a_proven_payment() {
    let world = World::seeded().await;
    let prepare = |minor| json!({ "walletId": WALLET, "amount": amount("XAF", minor) });
    let prepared = world.me("PrepareTopUp", prepare(2_000)).await.unwrap();
    let id = prepared["topupId"].as_str().unwrap().to_owned();
    let other = OutsideCard {
        reference: "out-1".to_owned(),
        holder_name: "Bob Other".to_owned(),
    };
    let mut context = world.context();
    let refused = world.module.top_up_card(&mut context, &id, &other).await;
    assert_eq!(refused, Err(CardError::OutsideCardRefused));
    let own = OutsideCard {
        holder_name: "ada  EXAMPLE".to_owned(),
        ..other
    };
    world
        .module
        .top_up_card(&mut context, &id, &own)
        .await
        .unwrap();
    // A new card: what it may bring in the first days is small.
    let more = world.me("PrepareTopUp", prepare(1_500)).await.unwrap();
    let more = more["topupId"].as_str().unwrap().to_owned();
    let limit = world.module.top_up_card(&mut context, &more, &own).await;
    assert_eq!(limit, Err(CardError::TopupLimit));
    world.run_due().await;
    assert!(world.outside.get().topped_up.is_empty());
    world.outside.get().paid = Some(true);
    world.run_due().await;
    world.run_due().await;
    assert_eq!(world.outside.get().topped_up.get(&id), Some(&2_000));
    assert_eq!(world.outside.get().topped_up.len(), 1);
}

// Verifies: CRD-077.
// Example: CRD-077/a.
#[tokio::test(flavor = "multi_thread")]
async fn closing_lists_what_is_open_and_ends_every_card() {
    let world = World::seeded().await;
    world.outside.get().balance.insert(WALLET.to_owned(), 0);
    let clearing = json!({ "clearingRef": "c", "cardRef": "ref-1",
        "amount": amount("XAF", 15), "billingAmount": amount("XAF", 15), "lastOfAuthorisation": true });
    world.processor("HandleClearing", clearing).await.unwrap();
    let holder = kit_ids::PartyId::parse(PERSON).unwrap();
    let mut context = world.context();
    let open = world
        .module
        .obligations(&mut context, holder)
        .await
        .unwrap();
    let open: Vec<String> = open.iter().map(|o| o.write().to_string()).collect();
    let open = open.join(" ");
    for wanted in ["cancel_card", "pay_debt", "wait_for_clearing"] {
        assert!(open.contains(wanted), "{wanted}: {open}");
    }
    world.module.close(&mut context, holder).await.unwrap();
    world.module.close(&mut context, holder).await.unwrap();
    let live = "SELECT count(*) FROM cards.card WHERE holder = 'pty_01jv000000e00800000000000a' \
                AND state NOT IN ('replaced', 'cancelled', 'expired')";
    assert_eq!(world.ask(live), "0");
    assert_eq!(
        world.ask("SELECT string_agg(DISTINCT state, ' ') FROM cards.token"),
        "removed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn evidence_that_is_not_accepted_changes_no_dispute() {
    let world = World::seeded().await;
    paid(&world).await;
    let stored = "SELECT count(*) || '/' || coalesce(string_agg(d::text, ';'), '') \
                  FROM cards.dispute AS d";
    let documents = |count: usize| (0..count).map(|n| format!("file-{n}")).collect::<Vec<_>>();
    // Verifies: CRD-070, VER-005.
    let mut many = raise();
    many["evidenceRefs"] = json!(documents(11));
    let refused = world.me("RaiseDispute", many).await;
    assert_eq!(refused.unwrap_err(), "WLT-1915");
    assert!(world.ask(stored).starts_with("0/"));
    assert_eq!(world.events("disputeChanged"), "0");

    let raised = world.me("RaiseDispute", raise()).await.unwrap();
    let id = raised["disputeId"].as_str().unwrap().to_owned();
    let before = (world.ask(stored), world.events("disputeChanged"));
    for (case, refs) in [
        ("no file", Vec::new()),
        ("too many files", documents(11)),
        ("a file that the processor refuses", vec!["bad".to_owned()]),
    ] {
        let add = json!({ "disputeId": id, "evidenceRefs": refs });
        let refused = world.me("AddDisputeEvidence", add).await;
        assert_eq!(refused.unwrap_err(), "WLT-1915", "{case}");
        let after = (world.ask(stored), world.events("disputeChanged"));
        assert_eq!(after, before, "{case}");
    }
}
