// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program ends at each step boundary in turn and is started again.

use std::sync::atomic::Ordering;

use movement::{Fault, MovementState};

use crate::world::{World, key};

async fn each_boundary(screen: u8, wanted: MovementState) {
    let world = World::new().await;
    world.outside.screen.store(screen, Ordering::SeqCst);
    let (alice, bob) = (world.person(1_000_000).await, world.person(0).await);
    let mut boundaries = 0;
    for nth in 1.. {
        let quote = world
            .quote(&alice, bob.wallet, 1_000 + i64::from(nth))
            .await
            .unwrap();
        world.engine.stop_at(nth);
        let first = world.submit(&alice, &quote, key(nth), true).await;
        world.engine.stop_at(0);
        let stopped = matches!(first, Err(Fault::Stopped));
        // Started again, the recovery finds what is left, and a repeat tells what stands.
        world
            .engine
            .resume(&mut world.context(), i64::MAX / 2, 10)
            .await
            .unwrap();
        world.consistent();
        let done = world.submit(&alice, &quote, key(nth), true).await.unwrap();
        assert_eq!(done.state, wanted, "boundary {nth}");
        // The reason is the same, also when it was taken again from the stored refusal.
        let reason = done.reason.as_ref().map(kit_contract::Code::as_str);
        let refused = (wanted == MovementState::Refused).then_some("WLT-1110");
        assert_eq!(reason, refused, "boundary {nth}");
        world.consistent();
        if !stopped {
            break;
        }
        boundaries = nth;
    }
    assert!(boundaries >= 5, "{boundaries}");
    let movements = world.count("movement.movement");
    assert_eq!(movements, (boundaries + 1).to_string());
}

// Verifies: MOV-012, MOV-015, MOV-061, MOV-062. Example: MOV-015/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_completed_payment_survives_a_stop_at_every_boundary() {
    Box::pin(each_boundary(0, MovementState::Completed)).await;
}

// Verifies: MOV-061, MOV-062 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_payment_survives_a_stop_at_every_boundary() {
    Box::pin(each_boundary(1, MovementState::Refused)).await;
}
