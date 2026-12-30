// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who is asked to decide reads what they are to confirm, while it waits, and nobody else does
//! (MOV-052, TRF-024).

use movement::{
    Asks, ListRequest, Movement, MovementApi, MovementContent, MovementDecision, MovementState, op,
};

use crate::claims::sent;
use crate::joint::{joint, waiting};
use crate::reads::{all, general, get, list};
use crate::second::{Decides, decide, guarded, yes};
use crate::world::{Person, World, code, key};

fn to_decide() -> ListRequest {
    ListRequest {
        to_decide: true,
        ..all()
    }
}

async fn asks(world: &World, who: &Person) -> Vec<Movement> {
    list(world, who, to_decide()).await.movements
}

/// Nothing is there for this person, neither in the list nor by its ID.
async fn nothing(world: &World, who: &Person, of: &Movement) {
    assert_eq!(asks(world, who).await, []);
    assert_eq!(general(get(world, who, of).await), 4);
}

fn nothing_private(movement: &Movement) {
    assert!(movement.quote_id.is_none() && movement.approval_id.is_none());
    assert!(movement.hold_id.is_none() && movement.note_ref.is_none());
    assert!(movement.initiator.device_id.is_none());
}

fn keys(content: &MovementContent) -> Vec<&str> {
    content.rows.iter().map(|row| row.key.as_str()).collect()
}

// Verifies: MOV-052 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_second_person_reads_the_content_only_while_it_waits() {
    let world = World::new().await;
    let (child, bob) = (world.person(50_000).await, world.person(0).await);
    let (guardian, stranger) = (world.person(0).await, world.person(0).await);
    world.guardians(child.party, &[guardian.party]);
    let quote = guarded(&world, &child, &bob, 1_000).await;
    let of_key = key(world.next());
    let waits = world.submit(&child, &quote, of_key, true).await.unwrap();
    assert_eq!(waits.state, MovementState::AwaitingApproval);
    // By its ID, exactly the content that the payer has confirmed.
    let read = get(&world, &guardian, &waits).await.unwrap().details;
    assert_eq!(read.content, quote.content);
    assert_eq!(read.history, []);
    nothing_private(&read.movement);
    // The list names it for whom the directory says may be asked, under the same rule.
    for (who, rule, count) in [
        (&guardian, "guardian", 1),
        (&stranger, "another", 0),
        (&bob, "", 0),
    ] {
        let named = Asks {
            owners: vec![(child.party, rule.to_owned())],
            wallets: vec![child.wallet],
        };
        world.outside.asks.lock().unwrap().insert(who.party, named);
        assert_eq!(asks(&world, who).await.len(), count, "{rule}");
    }
    nothing(&world, &stranger, &waits).await;
    nothing(&world, &bob, &waits).await;
    // It is none of their own movements, and the payer decides nothing.
    assert_eq!(list(&world, &guardian, all()).await.movements, []);
    assert_eq!(asks(&world, &child).await, []);
    let own = get(&world, &child, &waits).await.unwrap().details;
    assert!(own.content.is_none());
    // No other filter goes with it.
    let mixed = ListRequest {
        movement_type: Some(code("p2p_transfer")),
        ..to_decide()
    };
    let call = world
        .admitted::<op::List>(&guardian, None, key(world.next()))
        .unwrap();
    let mut ctx = world.context();
    let mixed = MovementApi::list(&world.engine, &mut ctx, &call, mixed).await;
    assert_eq!(general(mixed), 2);
    // Decided, it is gone for them.
    let done = decide(&world, &waits, yes(&world, &guardian, &quote)).await;
    assert_eq!(done.unwrap().state, MovementState::Completed);
    nothing(&world, &guardian, &waits).await;
}

// Verifies: MOV-052 (S).
#[tokio::test(flavor = "multi_thread")]
async fn after_its_time_nobody_reads_what_waited() {
    let world = World::new().await;
    let (child, bob) = (world.person(50_000).await, world.person(0).await);
    let guardian = world.person(0).await;
    world.guardians(child.party, &[guardian.party]);
    let named = Asks {
        owners: vec![(child.party, "guardian".to_owned())],
        wallets: Vec::new(),
    };
    let asks_of = &world.outside.asks;
    asks_of.lock().unwrap().insert(guardian.party, named);
    let quote = guarded(&world, &child, &bob, 1_000).await;
    let of_key = key(world.next());
    let waits = world.submit(&child, &quote, of_key, true).await.unwrap();
    assert_eq!(asks(&world, &guardian).await.len(), 1);
    world.at("2026-03-10T23:00:00.000Z");
    assert_eq!(world.state_of(&waits), "awaiting_approval");
    nothing(&world, &guardian, &waits).await;
}

// Verifies: MOV-052 (S).
#[tokio::test(flavor = "multi_thread")]
async fn each_holder_of_a_joint_wallet_reads_what_waits_for_them_page_by_page() {
    let world = World::new().await;
    let bob = world.person(0).await;
    let joint = joint(&world, 3, wallets::WalletSigning::All, 100_000).await;
    let named = Asks {
        owners: Vec::new(),
        wallets: vec![joint.wallet],
    };
    for one in &joint.all {
        let asks = &world.outside.asks;
        asks.lock().unwrap().insert(one.party, named.clone());
    }
    let mut all = Vec::new();
    for units in [1_000, 1_001, 1_002] {
        all.push(waiting(&world, &joint, &bob, units).await);
    }
    let [owner, second, third] = &joint.all[..] else {
        panic!("three holders")
    };
    assert_eq!(asks(&world, owner).await, []);
    let mut seen = Vec::new();
    let mut page = ListRequest {
        page_size: Some(2),
        ..to_decide()
    };
    loop {
        let answer = list(&world, second, page.clone()).await;
        assert!(answer.movements.len() <= 2);
        seen.extend(answer.movements.into_iter().map(|one| one.movement_id));
        let Some(next) = answer.next_page_token else {
            break;
        };
        page.page_token = Some(next);
    }
    seen.sort_by_key(|id| id.to_bytes());
    let mut wanted: Vec<_> = all.iter().map(|one| one.1.movement_id).collect();
    wanted.sort_by_key(|id| id.to_bytes());
    assert_eq!(seen, wanted);
    // Whoever has confirmed is not asked again; the other one still is.
    let (quote, waits) = &all[0];
    let first = decide(&world, waits, yes(&world, second, quote)).await;
    assert_eq!(first.unwrap().state, MovementState::AwaitingApproval);
    assert_eq!(asks(&world, second).await.len(), 2);
    assert_eq!(asks(&world, third).await.len(), 3);
    let read = get(&world, third, waits).await.unwrap().details;
    assert_eq!(read.content, quote.content);
    let last = decide(&world, waits, yes(&world, third, quote)).await;
    assert_eq!(last.unwrap().state, MovementState::Completed);
    let no = Decides {
        who: third,
        decision: MovementDecision::Decline,
        approval: None,
    };
    decide(&world, &all[1].1, no).await.unwrap();
    assert_eq!(asks(&world, third).await.len(), 1);
    assert_eq!(asks(&world, second).await.len(), 1);
}

// Verifies: TRF-024 (I, S).
#[tokio::test(flavor = "multi_thread")]
async fn who_has_the_number_reads_the_claim_and_can_sign_just_that() {
    let sent = sent().await;
    let world = &sent.world;
    let waits = sent.waits(30_000).await;
    let (who, stranger) = (sent.claimant().await, world.person(0).await);
    nothing(world, &who, &waits).await;
    let offers = &sent.phones.1;
    let offer = (who.party, waits.movement_id, who.wallet);
    offers.lock().unwrap().push(offer);
    nothing(world, &stranger, &waits).await;
    let listed = asks(world, &who).await;
    assert_eq!(listed.len(), 1);
    let read = get(world, &who, &waits).await.unwrap().details;
    for movement in [&listed[0], &read.movement] {
        nothing_private(movement);
        assert!(movement.total.is_none() && movement.charges.is_empty());
    }
    let content = read.content.unwrap();
    assert_eq!(content.act.as_str(), "payment_claim");
    assert_eq!(content.r#ref.to_string(), waits.movement_id.to_string());
    let shown = [
        "amount",
        "to_account",
        "to_name",
        "name_check",
        "charges",
        "total",
    ];
    assert_eq!(keys(&content), shown);
    // The payer reads their own movement and is not offered it, even with the number.
    let offer = (sent.alice.party, waits.movement_id, sent.alice.wallet);
    offers.lock().unwrap().push(offer);
    assert_eq!(asks(world, &sent.alice).await, []);
    // A wallet of somebody else is never shown.
    let offer = (stranger.party, waits.movement_id, who.wallet);
    offers.lock().unwrap().push(offer);
    assert!(get(world, &stranger, &waits).await.is_err());
    let taken = sent.take(&who, &waits, 30_000).await.unwrap();
    assert_eq!(taken.state, MovementState::Completed);
    assert_eq!(asks(world, &who).await, []);
}
