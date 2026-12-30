// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::sync::atomic::Ordering;

use kit_contract::shared::closure::{self, ClosureParticipant, ObligationKind};
use kit_contract::{Admitted, Module};
use kit_ids::PartyId;

use crate::mandates::module;
use crate::owed::{carded, cleared, merchant_with, own, shop};
use crate::world::World;

// Verifies: MOV-063 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_daily_check_lists_what_is_neither_final_nor_queued() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    world.pay(&alice, bob.wallet, 1_000).await;
    world.outside.sea.shut.store(true, Ordering::SeqCst);
    let waits = world.send_out(&alice, 1_000).await;
    let mut context = world.context();
    let engine = &world.engine;
    let listed = engine.unaccounted(&mut context, i64::MAX, None, 10).await;
    let listed = listed.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].movement, waits.movement_id);
    let early = engine.unaccounted(&mut context, 0, None, 10).await;
    assert_eq!(early.unwrap(), Vec::new());
    let alarms = "SELECT count(*) FROM movement.alert WHERE kind = 'stranded'";
    assert_eq!(world.db.ask(alarms).trim(), "1");
    let role = world.db.psql("movement", &["DELETE FROM movement.alert"]);
    assert!(role.is_err());

    // Verifies: MOV-094.
    let owed = engine
        .obligations(&mut context, alice.party, None, 10)
        .await;
    assert_eq!(owed.unwrap(), listed);
    let none = engine.obligations(&mut context, bob.party, None, 10).await;
    assert_eq!(none.unwrap(), Vec::new());
}

async fn left(world: &World, party: PartyId) -> Vec<(ObligationKind, String, String)> {
    let admitted: Admitted<closure::op::ListObligations> = module(world, Module::Onboarding, None);
    let request = closure::ListObligationsRequest { party_id: party };
    let context = &mut world.context();
    let engine = &world.engine;
    let answer = ClosureParticipant::list_obligations(engine, context, &admitted, request).await;
    let listed = answer.unwrap().obligations.into_iter();
    listed
        .map(|one| {
            let reference = one.reference.unwrap().to_string();
            (one.kind, reference, one.action.as_str().to_owned())
        })
        .collect()
}

async fn closes(world: &World, party: PartyId) -> bool {
    let admitted: Admitted<closure::op::Close> = module(world, Module::Onboarding, None);
    let closure_id = kit_ids::CaseId::new(&*world.clock, &*world.random);
    let request = closure::CloseRequest {
        party_id: party,
        closure_id,
    };
    let context = &mut world.context();
    let closed = ClosureParticipant::close(&world.engine, context, &admitted, request).await;
    if let Err(open) = &closed {
        assert!(format!("{open:?}").contains("WLT-1109"), "{open:?}");
    }
    closed.is_ok()
}

// Verifies: MOV-094 (I).
#[tokio::test(flavor = "multi_thread")]
async fn whoever_leaves_sees_every_open_payment_and_every_debt() {
    use ObligationKind::{Balance, PendingPayment};
    let bench = carded().await;
    let world = &bench.world;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    assert_eq!(left(world, alice.party).await, Vec::new());
    assert!(closes(world, alice.party).await);
    // More payments than one page reads, and a debt.
    world.outside.sea.shut.store(true, Ordering::SeqCst);
    let mut waits = Vec::new();
    for _ in 0..101 {
        let id = world.send_out(&alice, 100).await.movement_id;
        waits.push((PendingPayment, id.to_string(), "wait".to_owned()));
    }
    let listed = left(world, alice.party).await;
    assert_eq!(listed.len(), 101);
    assert!(waits.iter().all(|one| listed.contains(one)));
    assert!(!closes(world, alice.party).await);
    cleared(world, &bob, 500).await.unwrap();
    let debt = |owner: String| vec![(Balance, owner, "pay_debt".to_owned())];
    assert_eq!(left(world, bob.party).await, debt(bob.party.to_string()));
    assert!(!closes(world, bob.party).await);

    // The debt of a shop is that of the person behind it.
    let (id, keeper, _, paid) = merchant_with(&bench, (0, 0, 0)).await;
    let ends = (shop(id), own("1110"));
    let request = crate::owed::asked("chargeback", ends, 700, Some(paid));
    crate::owed::started(world, Module::Cards, request)
        .await
        .unwrap();
    assert_eq!(left(world, keeper.party).await, debt(id.to_string()));
    // A debt that is paid holds nobody.
    world.fund(bob.wallet, 500).await;
    let ends = (crate::owed::at(bob.wallet), own("1320"));
    let request = crate::owed::asked("debt_recovery", ends, 500, None);
    crate::owed::started(world, Module::Cards, request)
        .await
        .unwrap();
    assert_eq!(left(world, bob.party).await, Vec::new());
    assert!(closes(world, bob.party).await);
}
