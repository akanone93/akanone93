// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What others learn of a movement: events, look-ups and searches.

use std::sync::atomic::Ordering;

use kit_contract::{Code, Module, UuidText};
use movement::{
    Class, ListRequest, MovementApi, MovementEndpointKind, MovementLookup, MovementOutcome,
    MovementState, op,
};

use crate::cancel::cancel;
use crate::mandates::{mandate, pay, quote, state};
use crate::proofs::{endpoint, quoted};
use crate::sea::Say;
use crate::world::{Person, World, code, key};

const SAMPLES: [(&str, &str); 6] = [
    (
        "completed",
        include_str!("../../../../../registers/samples/movement/completed.json"),
    ),
    (
        "cancelled",
        include_str!("../../../../../registers/samples/movement/cancelled.json"),
    ),
    (
        "refused",
        include_str!("../../../../../registers/samples/movement/refused.json"),
    ),
    (
        "failed",
        include_str!("../../../../../registers/samples/movement/failed.json"),
    ),
    (
        "pending",
        include_str!("../../../../../registers/samples/movement/pending.json"),
    ),
    (
        "linked",
        include_str!("../../../../../registers/samples/movement/linked.json"),
    ),
];

// Verifies: MOV-093 (C).
#[tokio::test(flavor = "multi_thread")]
async fn every_event_has_the_form_of_the_register_and_the_reference_of_the_payment() {
    let world = World::new().await;
    let (alice, bob) = (world.person(1_000_000).await, world.person(0).await);
    let reference = Some("INV-2026/77");
    let to = || endpoint(MovementEndpointKind::Wallet, &bob.wallet.to_string());
    let submit = async |quote: movement::MovementQuote| {
        assert_eq!(quote.structured_reference, reference.map(code));
        let of_key = key(world.next());
        world.submit(&alice, &quote, of_key, true).await.unwrap()
    };
    let wallet = quoted(&world, &alice, ("p2p_transfer", to()), 1_000, reference).await;
    let paid = submit(wallet.unwrap()).await;
    assert_eq!(paid.structured_reference, reference.map(code));
    let refused = quoted(&world, &alice, ("p2p_transfer", to()), 2_000, reference).await;
    world.outside.screen.store(1, Ordering::SeqCst);
    submit(refused.unwrap()).await;
    world.outside.screen.store(0, Ordering::SeqCst);
    let out = async |units| {
        let to = world.payee(&alice).to_string();
        let to = endpoint(MovementEndpointKind::ExternalAccount, &to);
        let asked = quoted(&world, &alice, ("bank_transfer_out", to), units, reference).await;
        submit(asked.unwrap()).await
    };
    let says = |say| world.outside.sea.send_says.lock().unwrap().push_back(say);
    out(1_000).await;
    says(Say::Is(Class::Refused));
    out(2_000).await;
    world.outside.sea.shut.store(true, Ordering::SeqCst);
    let waits = out(3_000).await;
    cancel(&world, &alice, &waits).await.unwrap();
    crate::reversal::reverse(&world, paid.movement_id, true, 900, None)
        .await
        .unwrap();
    for (name, sample) in SAMPLES {
        let kind = format!("movement.{name}.v1");
        let sample = sample.replace('\'', "''");
        // Members that the register does not know, and those of the row that are missing.
        let wrong = world.db.ask(&format!(
            "WITH s AS (SELECT '{sample}'::jsonb -> 'data' AS d), o AS (SELECT data::jsonb AS d \
             FROM movement.kit_outbox WHERE kind = '{kind}') \
             SELECT (SELECT count(*) FROM o) || ' ' || (SELECT count(*) FROM o, s, \
             jsonb_object_keys(o.d) AS k WHERE NOT s.d ? k) || ' ' || (SELECT count(*) FROM o \
             WHERE NOT o.d ?& array['movementId', 'movementType', 'state', 'channel'] \
             OR (o.d ->> 'movementType' <> 'reversal' AND (NOT o.d ? 'quoteId' \
             OR o.d ->> 'structuredReference' IS DISTINCT FROM 'INV-2026/77'))) || ' ' || \
             (SELECT count(*) FROM o, s, jsonb_each(o.d) AS e \
             WHERE jsonb_typeof(e.value) <> jsonb_typeof(s.d -> e.key))"
        ));
        let (count, rest) = wrong.trim().split_once(' ').unwrap();
        assert_ne!(count, "0", "{name}");
        assert_eq!(rest, "0 0 0", "{name}");
    }
}

fn filter() -> ListRequest {
    ListRequest {
        quote_id: None,
        structured_reference: None,
        network_ref: None,
        party_id: None,
        endpoint: None,
        movement_type: None,
        state: None,
        from_amount: None,
        to_amount: None,
        from: None,
        to: None,
        page_size: None,
        page_token: None,
        to_decide: false,
    }
}

// Verifies: MOV-092 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_is_found_by_its_own_reference_and_by_that_of_the_network() {
    let world = World::new().await;
    let (alice, bob) = (world.person(1_000_000).await, world.person(0).await);
    let eve = world.person(1_000_000).await;
    let to = || endpoint(MovementEndpointKind::Wallet, &bob.wallet.to_string());
    for (who, reference) in [(&alice, "INV-1"), (&alice, "INV-2"), (&eve, "INV-1")] {
        let asked = quoted(&world, who, ("p2p_transfer", to()), 1_000, Some(reference));
        let asked = asked.await.unwrap();
        world
            .submit(who, &asked, key(world.next()), true)
            .await
            .unwrap();
    }
    "NET-77".clone_into(&mut world.outside.sea.reference.lock().unwrap());
    let sent = world.send_out(&alice, 1_000).await;
    let answers = &world.outside.sea.ask_says;
    answers.lock().unwrap().push_back(Say::Is(Class::Done));
    world.at("2026-03-10T09:05:00.000Z");
    world.work().await;
    let found = async |who: &Person, filter: ListRequest| {
        let call = world
            .admitted::<op::List>(who, None, key(world.next()))
            .unwrap();
        let mut context = world.context();
        let answer = MovementApi::list(&world.engine, &mut context, &call, filter).await;
        answer.unwrap().movements
    };
    let by = |reference: &str| ListRequest {
        structured_reference: Some(Code::parse(reference).unwrap()),
        ..filter()
    };
    assert_eq!(found(&alice, by("INV-1")).await.len(), 1);
    assert_eq!(found(&alice, by("INV-2")).await.len(), 1);
    assert_eq!(found(&alice, by("INV-3")).await.len(), 0);
    // The receiver reads the number of both invoices, a payer only their own.
    assert_eq!(found(&bob, by("INV-1")).await.len(), 2);
    assert_eq!(found(&eve, by("INV-2")).await.len(), 0);
    let network = |reference: &str| ListRequest {
        network_ref: Some(Code::parse(reference).unwrap()),
        ..filter()
    };
    let own = found(&alice, network("net-77")).await;
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].movement_id, sent.movement_id);
    assert_eq!(found(&eve, network("NET-77")).await.len(), 0);
}

// Verifies: MOV-096 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_module_reads_state_outcome_and_reason_of_what_it_asked_for() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let id = mandate(&world, &alice, &bob, 2_000).await;
    let first = quote(&world, (id, 1), (&alice, &bob), 100).await.unwrap();
    let second = quote(&world, (id, 2), (&alice, &bob), 100).await.unwrap();
    pay(&world, (id, 1), &first).await.unwrap();
    // The second one in the same week is refused, and the reason is told.
    pay(&world, (id, 2), &second).await.unwrap();
    let of = async |lookup| state(&world, Module::Transfers, lookup).await.unwrap();
    let done = of(MovementLookup::QuoteId(first.quote_id)).await;
    let done = done.standing.unwrap();
    assert_eq!(
        (done.state, done.outcome, done.reason),
        (MovementState::Completed, MovementOutcome::Known, None)
    );
    let refused = of(MovementLookup::QuoteId(second.quote_id)).await;
    assert!(!refused.may_follow);
    let refused = refused.standing.unwrap();
    assert_eq!(refused.state, MovementState::Refused);
    assert_eq!(refused.reason, Some(code("WLT-1121")));
}

// Verifies: MOV-096 (F).
#[tokio::test(flavor = "multi_thread")]
async fn after_a_stop_the_module_learns_whether_its_payment_exists_or_can_follow() {
    let world = World::new().await;
    let bob = world.person(0).await;
    let (mut open, mut none) = (0, 0);
    for nth in 1..=10 {
        world.at("2026-03-10T09:00:00.000Z");
        let alice = world.person(10_000).await;
        let id = mandate(&world, &alice, &bob, 2_000).await;
        let quoted = quote(&world, (id, 1), (&alice, &bob), 100).await.unwrap();
        world.engine.stop_at(nth);
        let first = pay(&world, (id, 1), &quoted).await;
        world.engine.stop_at(0);
        let lookup = || MovementLookup::QuoteId(quoted.quote_id);
        let said = state(&world, Module::Transfers, lookup()).await.unwrap();
        let stored = format!(
            "SELECT count(*) FROM movement.movement WHERE party = '{}'",
            alice.party
        );
        // Whatever the caller heard, the answer is what stands in the database.
        assert_eq!(said.standing.is_some(), world.number(&stored) == 1, "{nth}");
        assert_eq!(said.may_follow, said.standing.is_none(), "{nth}");
        if first.is_err() && said.standing.is_some() {
            open += 1;
            world.work().await;
            let after = state(&world, Module::Transfers, lookup()).await.unwrap();
            assert_eq!(after.standing.unwrap().state, MovementState::Completed);
        }
        if said.standing.is_none() {
            // Once the quote has ended nothing can follow, and nothing does.
            none += 1;
            world.clock.set(quoted.expires_at);
            let after = state(&world, Module::Transfers, lookup()).await.unwrap();
            assert!(after.standing.is_none() && !after.may_follow, "{nth}");
            world.at("2026-03-10T09:00:00.000Z");
            assert!(pay(&world, (id, 1), &quoted).await.is_err());
        }
    }
    assert!(open > 0, "{open} {none}");
    let unused = UuidText::parse("0192f0c1-0000-4000-8000-999999999999").unwrap();
    let unused = state(&world, Module::Transfers, MovementLookup::Key(unused)).await;
    assert!(unused.unwrap().standing.is_none());
}
