// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Transfers to a number without a wallet: only the holder of the number now may claim, and
//! a claim ends exactly once.

#![allow(clippy::indexing_slicing, reason = "a test may stop at a broken world")]

use kit_contract::Halted;
use kit_ids::{MovementId, PartyId, QuoteId};
use serde_json::json;
use transfers::*;

use crate::requests::{later, moved};
use crate::world::*;

pub(crate) fn movement(n: u32) -> MovementId {
    MovementId::parse(&format!("mov_01m8qedc00e00800000000000{n}")).unwrap()
}

fn party(id: &str) -> PartyId {
    PartyId::parse(id).unwrap()
}

/// I send ETB 300.00 to a number that no customer has, and movement holds it.
pub(crate) async fn sent(world: &World, key: u32, n: u32) -> QuoteId {
    // While it is sent, nobody has the number.
    let held: Vec<_> = {
        let mut state = world.around.state();
        let (with, without) = state
            .people
            .drain(..)
            .partition(|p| p.phones.contains(&phone(8)));
        state.people = without;
        with
    };
    let to = json!({"phone": phone(8)});
    let done = world.prepare(key, payment(to, 30_000)).await.unwrap();
    assert_eq!(done.quote.movement_type.as_str(), "claim_transfer");
    assert!(done.payee_id.is_none());
    let mut context = world.context();
    let quote = done.quote.quote_id;
    for _ in 0..2 {
        world
            .module
            .movement_waiting(&mut context, quote, movement(n))
            .await
            .unwrap();
    }
    world.around.state().people.extend(held);
    quote
}

/// The number becomes that of a new customer.
pub(crate) fn joins(world: &World) {
    let mut person = world.around.state().people[1].clone();
    NEWCOMER.clone_into(&mut person.party_id);
    person.phones = vec![phone(8)];
    person.wallet = world
        .around
        .state()
        .wallets
        .iter()
        .find(|w| w.owner == NEWCOMER)
        .cloned();
    world.around.state().people.push(person);
}

pub(crate) async fn claim(world: &World, n: u32, who: &str) -> String {
    let mut context = world.context();
    let done = world
        .module
        .may_claim(&mut context, movement(n), party(who))
        .await;
    code(done.map_err(|refusal| Halted::from(kit_contract::Halt::from(refusal))))
}

async fn offers(world: &World, who: &str) -> Vec<ClaimOffer> {
    let mut context = world.context();
    world
        .module
        .claim_offers(&mut context, party(who))
        .await
        .unwrap()
}

pub(crate) fn state(world: &World, n: u32) -> String {
    let id = movement(n);
    world.db.ask(&format!(
        "SELECT state FROM transfer.claim WHERE movement_id = '{id}'"
    ))
}

// Verifies: TRF-023, TRF-024, TRF-026 (I).
#[tokio::test(flavor = "multi_thread")]
async fn only_the_holder_of_the_number_now_is_offered_the_money() {
    let world = World::new().await;
    sent(&world, 1, 1).await;
    assert_eq!(
        world.db.ask(
            "SELECT count(*) FROM transfer.kit_outbox o \
             WHERE o::text LIKE '%claimWaiting%'"
        ),
        "1"
    );
    // Nobody has the number yet.
    assert_eq!(claim(&world, 1, NEWCOMER).await, "WLT-0004");
    joins(&world);
    let offered = offers(&world, NEWCOMER).await;
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0].amount, birr(30_000));
    // The content is written by `movement`; the offer names what it is written from.
    assert_eq!(offered[0].movement_id, movement(1));
    let state = world.around.state();
    let mut own = state.wallets.iter().filter(|w| w.owner == NEWCOMER);
    let own = own.next().unwrap().wallet_id.clone();
    drop(state);
    assert_eq!(offered[0].wallet_id.to_string(), own);
    assert_eq!(claim(&world, 1, NEWCOMER).await, "");
    // The sender and a stranger learn nothing.
    for other in [ME, BOB] {
        assert_eq!(claim(&world, 1, other).await, "WLT-0004");
        assert!(offers(&world, other).await.is_empty());
    }
    // The number goes to another person: the one who had it has nothing to claim.
    world.around.state().people[1].phones.push(phone(8));
    assert_eq!(claim(&world, 1, NEWCOMER).await, "WLT-0004");
    world.around.state().people[1].phones.pop();
    // A sender that the holder blocks is not offered.
    world.owner(&format!(
        "INSERT INTO transfer.sender_block (party_id, blocked_party_id) \
         VALUES ('{NEWCOMER}', '{ME}')"
    ));
    assert_eq!(claim(&world, 1, NEWCOMER).await, "WLT-0004");
    assert!(offers(&world, NEWCOMER).await.is_empty());
}

// Verifies: TRF-025, TRF-026.
// Example: TRF-026/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_claim_ends_exactly_once() {
    let world = World::new().await;
    let quote = sent(&world, 1, 1).await;
    joins(&world);
    for statement in [
        "UPDATE transfer.claim SET state = 'claimed'".to_owned(),
        format!("UPDATE transfer.claim SET claimant_party_id = '{ME}'"),
        "UPDATE transfer.claim SET amount = 1".to_owned(),
        "DELETE FROM transfer.claim".to_owned(),
    ] {
        assert_ne!(world.as_module(&statement), "", "{statement}");
    }
    let mut context = world.context();
    let module = &world.module;
    module
        .movement_expired(&mut context, quote, movement(1))
        .await
        .unwrap();
    assert_eq!(state(&world, 1), "returned");
    assert_eq!(claim(&world, 1, NEWCOMER).await, "WLT-1807");
    assert!(offers(&world, NEWCOMER).await.is_empty());
    let completed = format!("INSERT INTO transfer.completed (quote_id) VALUES ('{quote}')");
    assert_ne!(world.as_module(&completed), "");
    assert_ne!(
        world.as_module("UPDATE transfer.claim SET state = 'waiting'"),
        ""
    );

    // Claim and expiry at the same moment: one of them.
    let second = sent(&world, 2, 2).await;
    let mut other = world.context();
    let (claimed, expired) = tokio::join!(
        module.movement_completed(&mut context, second, movement(2)),
        module.movement_expired(&mut other, second, movement(2))
    );
    let done = world.count("completed");
    match state(&world, 2).as_str() {
        "claimed" => assert!(claimed.is_ok() && done == 1),
        "returned" => assert!(claimed.is_err() && done == 0),
        other => assert_eq!(other, "one end"),
    }
    drop(expired);

    // A cancellation by the sender, and an end that is told before the wait.
    let third = sent(&world, 3, 3).await;
    moved(&world, third, 3, "failed").await;
    assert_eq!(state(&world, 3), "cancelled");
    assert_eq!(claim(&world, 3, NEWCOMER).await, "WLT-1807");
    // Past its time it is not open, whatever movement has told so far.
    sent(&world, 4, 4).await;
    later(
        &world,
        "ALTER TABLE transfer.claim DISABLE TRIGGER guard; \
         UPDATE transfer.claim SET expires_at = now() - interval '1 s'; \
         ALTER TABLE transfer.claim ENABLE TRIGGER guard",
    );
    assert_eq!(claim(&world, 4, NEWCOMER).await, "WLT-1807");
}

// Verifies: TRF-023 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_claim_comes_only_from_a_wallet_and_never_to_an_own_number() {
    let world = World::new().await;
    let mut body = payment(json!({"phone": phone(8)}), 30_000);
    body["source"] = json!({"accountId": "lac_01m8qedc00e008000000000001"});
    assert_ne!(code(world.prepare(1, body).await), "");
    let mine = payment(json!({"phone": phone(0)}), 30_000);
    let done = world.prepare(2, mine).await;
    assert!(done.is_err() || done.unwrap().quote.movement_type.as_str() != "claim_transfer");
    assert_eq!(world.count("claim_quote"), 0);
}
