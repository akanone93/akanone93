// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Slow and failing systems, stop orders, pausing and the state after a restore.

use connectors::{
    CloseCallRequest, ConnectorApi, ConnectorCloseResult, ConnectorEvidence, ConnectorUse,
    PauseRequest, ResumeRequest, op,
};
use kit_contract::testing::admitted as of;
use kit_contract::{Caller, Code, Module, UuidText};
use kit_db::Cause;

use crate::calls::{BODY, admitted, direct, pay, round, state};
use crate::signer::stop;
use crate::sim::Mode;
use crate::world::{World, registration};

async fn pause(world: &World) {
    let caller = of::<op::Pause>(Caller::Staff).unwrap();
    let mut ctx = world.context();
    let done = ctx.transaction_boxed(Cause::operation("connector.Pause"), |tx| {
        let (caller, module) = (&caller, &world.module);
        Box::pin(async move {
            let request = PauseRequest {
                connector_id: Code::parse("net-a").unwrap(),
                hold_callbacks: true,
                reason_code: Code::parse("incident").unwrap(),
                note: None,
            };
            Ok::<_, kit_db::DbError>(module.pause(tx, caller, request).await.map(drop))
        })
    });
    done.await.unwrap().unwrap();
}

async fn resume(world: &World) {
    let caller = of::<op::Resume>(Caller::Staff).unwrap();
    let mut ctx = world.context();
    let done = ctx.transaction_boxed(Cause::operation("connector.Resume"), |tx| {
        let (caller, module) = (&caller, &world.module);
        Box::pin(async move {
            let request = ResumeRequest {
                connector_id: Code::parse("net-a").unwrap(),
                reason_code: Code::parse("solved").unwrap(),
            };
            Ok::<_, kit_db::DbError>(module.resume(tx, caller, request).await.map(drop))
        })
    });
    done.await.unwrap().unwrap();
}

async fn checks(world: &World) {
    let mut ctx = world.context();
    for _ in 0..3 {
        world.module.check(&mut ctx, "net-a").await.unwrap();
    }
}

// Verifies: CNX-033, CNX-034, CNX-035.
#[tokio::test(flavor = "multi_thread")]
async fn five_failures_open_the_breaker_and_only_probes_close_it() {
    let world = World::new().await;
    world.open("net-a").await;
    world.around.sim.set(Mode::Lost);
    for n in 1..=5 {
        pay(&world, n).await;
        round(&world).await;
    }
    assert_eq!(world.health("net-a"), "closed breaker");
    checks(&world).await;
    assert_eq!(
        world.health("net-a"),
        "closed breaker",
        "a good check is not enough"
    );
    world.around.sim.set(Mode::Honest);
    let mut ctx = world.context();
    for _ in 0..5 {
        world.advance(16_000);
        world.module.probe(&mut ctx, "net-a").await.unwrap();
    }
    assert_eq!(
        world.around.sim.received.lock().unwrap().len(),
        5,
        "no probe is a payment"
    );
    checks(&world).await;
    assert_eq!(world.health("net-a"), "healthy -");
}

// Verifies: CNX-031, CNX-032.
#[tokio::test(flavor = "multi_thread")]
async fn a_system_that_never_answers_holds_only_its_own_slots() {
    let world = World::new().await;
    world.around.settings.lock().unwrap().slots = 2;
    world.open("net-a").await;
    world.around.sim.set(Mode::Silent);
    let mut ids = Vec::new();
    for n in 1..=4 {
        ids.push(pay(&world, n).await);
    }
    let mut ctx = world.context();
    let mut running = world.module.send_due(&mut ctx, 100).await.unwrap();
    let pause = core::time::Duration::from_millis(200);
    for _ in 0..50 {
        if world.around.sim.received.lock().unwrap().len() >= 2 {
            break;
        }
        tokio::time::sleep(pause).await;
    }
    // The two that wait get no third beside them.
    tokio::time::sleep(pause).await;
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 2);
    let open = world.db.ask(
        "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
         AND state LIKE 'idle in transaction%'",
    );
    assert_eq!(open, "0", "no transaction is held while waiting");
    while running.join_next().await.is_some() {}
    let waiting = ids
        .iter()
        .filter(|id| state(&world, id).starts_with("waiting"))
        .count();
    assert_eq!(waiting, 2);
}

// Verifies: CNX-038, CNX-039, CNX-037.
// Example: CNX-039/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_order_outlasts_a_resume_and_a_restore_pauses_everything() {
    let world = World::new().await;
    world.open("net-a").await;
    let waiting = pay(&world, 1).await;
    let mut ctx = world.context();
    let order = stop(1, "connector:net-a");
    let mut forged = order.clone();
    forged.pop();
    assert!(world.module.stop(&mut ctx, &forged).await.is_err());
    assert_eq!(world.module.stop(&mut ctx, &order).await.unwrap(), 1);
    pause(&world).await;
    assert_eq!(world.health("net-a"), "paused staff");
    checks(&world).await;
    assert_eq!(world.health("net-a"), "paused staff", "no check opens it");
    resume(&world).await;
    checks(&world).await;
    world.advance(2_000);
    round(&world).await;
    assert_eq!(state(&world, &waiting), "waiting - -");
    assert!(world.around.sim.received.lock().unwrap().is_empty());
    let number = "SELECT next_request_number FROM connector.registration";
    let before: i64 = world.db.ask(number).parse().unwrap();
    world.module.restored(&mut ctx).await.unwrap();
    assert_eq!(world.health("net-a"), "paused restored");
    assert_eq!(
        world.db.ask(number).parse::<i64>().unwrap(),
        before + 1_000_000
    );
}

// Verifies: CNX-038.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_of_an_exit_holds_only_its_money() {
    let world = World::new().await;
    world.open("net-a").await;
    let mut ctx = world.context();
    world
        .module
        .stop(&mut ctx, &stop(1, "exit:network"))
        .await
        .unwrap();
    let id = pay(&world, 1).await;
    round(&world).await;
    assert_eq!(state(&world, &id), "waiting - -");
    assert!(world.around.sim.received.lock().unwrap().is_empty());
}

// Verifies: CNX-018, CNX-026.
#[tokio::test(flavor = "multi_thread")]
async fn requests_are_counted_and_an_old_open_call_is_asked_about_and_reported() {
    let world = World::new().await;
    world.open("net-a").await;
    let mut ctx = world.context();
    let mut registered = registration("net-a");
    registered.operations[1].per_minute = 1;
    let active = ConnectorUse::Active;
    world.release(&registered, active).await.unwrap();
    world.around.sim.set(Mode::Lost);
    let caller = admitted::<op::CallDirect>(Module::Identity);
    let first = direct(&world, 1, "SendNotice", BODY);
    assert!(
        world
            .module
            .call_direct(&mut ctx, &caller, first)
            .await
            .is_err()
    );
    let second = direct(&world, 2, "SendNotice", BODY);
    let caller = admitted::<op::CallDirect>(Module::Identity);
    let refused = world
        .module
        .call_direct(&mut ctx, &caller, second)
        .await
        .map(drop);
    assert!(
        format!("{refused:?}").contains("CONNECTOR_BUSY"),
        "{refused:?}"
    );
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 1);
    world.advance(31 * 60_000);
    for _ in 0..2 {
        world.module.enquire_due(&mut ctx, 10).await.unwrap();
    }
    assert_eq!(world.around.sim.enquiries.lock().unwrap().len(), 1);
    let items = "SELECT string_agg(kind, ',') FROM connector.open_item";
    assert_eq!(world.db.ask(items), "outcome_unknown");
}

// Verifies: CNX-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_success_after_a_refusal_keeps_the_state_and_reaches_the_owner() {
    let world = World::new().await;
    world.open("net-a").await;
    world.around.sim.set(Mode::Slow(1200));
    let id = pay(&world, 1).await;
    round(&world).await;
    let caller = admitted::<op::CloseCall>(Module::Movement);
    let request = CloseCallRequest {
        call_id: UuidText::parse(&id).unwrap(),
        result: ConnectorCloseResult::Refused,
        evidence: Some(ConnectorEvidence::Staff),
        evidence_ref: Some(Code::parse("case-17").unwrap()),
    };
    let mut ctx = world.context();
    let closed = ctx.transaction_boxed(Cause::operation("connector.CloseCall"), |tx| {
        let (caller, request, module) = (&caller, request.clone(), &world.module);
        Box::pin(async move {
            Ok::<_, kit_db::DbError>(module.close_call(tx, caller, request).await.is_ok())
        })
    });
    assert!(closed.await.unwrap());
    tokio::time::sleep(core::time::Duration::from_millis(900)).await;
    let kept = "SELECT state || ' ' || contradiction FROM connector.call";
    assert_eq!(world.db.ask(kept), "refused done");
    world.module.hand_over(&mut ctx, 10).await.unwrap();
    let results = world.around.book.results.lock().unwrap();
    assert!(results.iter().any(|r| r.contradiction));
}
