// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::sync::atomic::Ordering;

use crate::world::World;

// Verifies: MOV-063.
// Example: MOV-063/a.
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
