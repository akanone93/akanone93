// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Slow start, slow systems, hours, stop orders and hand-overs.

use core::time::Duration;

use connectors::{ConnectorUse, RepeatHandOverRequest, Rules, Settings, op};
use kit_contract::testing::admitted as of;
use kit_contract::{Caller, Code, UuidText};

use crate::calls::{pay, round, state};
use crate::signer::{lift, stop};
use crate::sim::Mode;
use crate::world::{World, registration};

async fn ready() -> World {
    let world = World::new().await;
    world.open("net-a").await;
    world
}

async fn check(world: &World) {
    let mut ctx = world.context();
    world.module.check(&mut ctx, "net-a").await.unwrap();
}

// Verifies: CNX-034.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_breaker_has_closed_the_slots_start_at_a_tenth() {
    let world = ready().await;
    *world.around.settings.lock().unwrap() = Settings {
        breaker_row: 1,
        breaker_probes: 1,
        ..Settings::default()
    };
    world.around.sim.set(Mode::NotSent);
    pay(&world, 1).await;
    round(&world).await;
    world.advance(16_000);
    let mut ctx = world.context();
    world.module.probe(&mut ctx, "net-a").await.unwrap();
    check(&world).await;
    world.around.sim.set(Mode::Silent);
    for n in 2..8 {
        pay(&world, n).await;
    }
    world.around.sim.received.lock().unwrap().clear();
    let mut running = world.module.send_due(&mut ctx, 100).await.unwrap();
    tokio::time::sleep(Duration::from_millis(250)).await;
    let first = world.around.sim.received.lock().unwrap().len();
    assert!((1..=2).contains(&first), "a tenth of 20 slots, not {first}");
    while running.join_next().await.is_some() {}
}

// Verifies: CNX-036.
#[tokio::test]
async fn a_slow_system_is_degraded_and_outside_its_hours_closed() {
    let world = ready().await;
    let slow = "INSERT INTO connector.attempt (call_id, connector_id, operation, kind, \
                number, sent_at, answered_at, version, document_id) \
                SELECT gen_random_uuid(), 'net-a', 'LookUpBill', 'read', 1, \
                now(), now() + make_interval(secs => 3), 'v', 'd' FROM generate_series(1, 100)";
    world.by_hand(slow).unwrap();
    check(&world).await;
    assert_eq!(world.health("net-a"), "degraded slow");
    let mut ctx = world.context();
    let mut narrow = registration("net-a");
    // The clock of the test stands at minute 53 of its day.
    narrow.rules = Rules {
        hours: vec![(600, 700)],
        ..Rules::default()
    };
    let active = ConnectorUse::Active;
    world
        .module
        .register(&mut ctx, &narrow, active)
        .await
        .unwrap();
    check(&world).await;
    assert_eq!(world.health("net-a"), "closed hours");
    narrow.rules.hours = vec![(0, 1440)];
    world
        .module
        .register(&mut ctx, &narrow, active)
        .await
        .unwrap();
    check(&world).await;
    assert_eq!(world.health("net-a"), "degraded slow");
}

// Verifies: CNX-038.
#[tokio::test]
async fn a_stop_order_is_told_to_the_program_it_concerns_and_a_lift_is_refused() {
    let world = ready().await;
    world.open("sms-a").await;
    let mut ctx = world.context();
    let order = stop(1, "connector:net-a");
    world.module.stop(&mut ctx, &order).await.unwrap();
    assert_eq!(*world.around.sim.stops.lock().unwrap(), vec![order]);
    assert_eq!(
        *world.around.other.stops.lock().unwrap(),
        Vec::<String>::new()
    );
    let lifted = world
        .module
        .stop(&mut ctx, &lift(2, "connector:net-a"))
        .await;
    assert!(
        format!("{lifted:?}").contains("SENDER_NOT_PROVEN"),
        "{lifted:?}"
    );
    assert_eq!(world.db.ask("SELECT count(*) FROM connector.stop"), "1");
}

fn repeat(call: &str) -> RepeatHandOverRequest {
    RepeatHandOverRequest {
        call_id: Some(UuidText::parse(call).unwrap()),
        callback_id: None,
        reason_code: Code::parse("owner_fault").unwrap(),
    }
}

// Verifies: CNX-019.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_not_stored_for_a_day_is_listed_and_can_be_handed_over_again() {
    let world = ready().await;
    let id = pay(&world, 1).await;
    let staff = || of::<op::RepeatHandOver>(Caller::Staff).unwrap();
    let early = change!(
        world,
        op::RepeatHandOver,
        repeat_hand_over,
        staff(),
        repeat(&id)
    );
    assert!(format!("{early:?}").contains("ILLEGAL_STATE"), "{early:?}");
    round(&world).await;
    *world.around.book.failing.lock().unwrap() = true;
    let mut ctx = world.context();
    world.module.hand_over(&mut ctx, 10).await.unwrap();
    assert_eq!(
        world.module.not_handed_over(&mut ctx, 10).await.unwrap(),
        Vec::<String>::new()
    );
    world.advance(86_401_000);
    let listed = world.module.not_handed_over(&mut ctx, 10).await.unwrap();
    assert_eq!(listed, vec![id.clone()]);
    *world.around.book.failing.lock().unwrap() = false;
    world.module.hand_over(&mut ctx, 10).await.unwrap();
    change!(
        world,
        op::RepeatHandOver,
        repeat_hand_over,
        staff(),
        repeat(&id)
    )
    .unwrap();
    world.module.hand_over(&mut ctx, 10).await.unwrap();
    assert_eq!(world.around.book.results.lock().unwrap().len(), 3);
}

// Verifies: CNX-017.
#[tokio::test(flavor = "multi_thread")]
async fn a_system_that_only_sends_statements_is_never_asked() {
    let world = World::new().await;
    let mut registration = registration("net-a");
    registration.operations[0].enquiry = "statement_only";
    let mut ctx = world.context();
    for r#use in [ConnectorUse::Prepared, ConnectorUse::Active] {
        world
            .module
            .register(&mut ctx, &registration, r#use)
            .await
            .unwrap();
    }
    for _ in 0..3 {
        check(&world).await;
    }
    world.around.sim.set(Mode::Lost);
    let id = pay(&world, 1).await;
    round(&world).await;
    assert!(state(&world, &id).starts_with("unknown"));
    world.advance(3_600_000);
    world.module.enquire_due(&mut ctx, 10).await.unwrap();
    assert_eq!(*world.around.sim.enquiries.lock().unwrap(), Vec::new());
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 1);
}
