// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sign-in and parallel use: never two leading systems.

use std::sync::atomic::Ordering;

use kit_ids::PartyId;
use kit_money::Instant;
use migration::{Leading, Movement, Progress, Standing};
use serde_json::{Value, json};

use crate::flow::{FILES, PEOPLE, totals};
use crate::world::{APPROVER, PREPARER, World, money};

/// A world with customers taken over, and the party of the first one.
pub(crate) async fn taken_over() -> (World, String, String) {
    let world = World::new().await;
    let run = world.approved(&FILES, &totals()).await;
    world.live.state.lock().unwrap().safeguarded = totals().to_vec();
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    let party = world.db.ask(
        "SELECT target FROM migration.imported WHERE object_type = 'person' ORDER BY line LIMIT 1",
    );
    (world, run, party)
}

async fn leading(world: &World, party: &str) -> Leading {
    let party = PartyId::parse(party).unwrap();
    let mut context = world.context();
    world.module.leading(&mut context, party).await.unwrap()
}

async fn switch(world: &World, party: &str) -> Result<Value, String> {
    world
        .ask(PREPARER, "StartSwitch", json!({"partyId": party}))
        .await
}

// Until the waves decide who may move (MIG-070), nobody switches unless it is opened.
#[tokio::test]
async fn nobody_switches_while_switching_is_closed() {
    let (world, _, party) = taken_over().await;
    world.settings.switching.store(false, Ordering::SeqCst);
    let refused = switch(&world, &party).await.unwrap_err();
    assert!(refused.contains("WLT-0013"), "{refused}");
    assert_eq!(leading(&world, &party).await, Leading::Old);
    world.settings.switching.store(true, Ordering::SeqCst);
    switch(&world, &party).await.unwrap();
}

// Verifies: MIG-060, MIG-062, MIG-063, MIG-064, MIG-065.
// Example: MIG-063/a, MIG-064/a.
#[tokio::test]
async fn a_switch_moves_the_lead_only_when_the_money_agrees() {
    let (world, run, party) = taken_over().await;
    assert_eq!(leading(&world, &party).await, Leading::Old);
    {
        let mut sides = world.systems.state.lock().unwrap();
        sides.old_down = true;
        sides.new_holds = vec![money("KWD", 500)];
        sides.old_stands = Standing {
            balances: vec![money("KWD", 500)],
            pending: vec![money("KWD", 200)],
        };
    }
    assert_eq!(switch(&world, &party).await, Err("WLT-2609".into()));
    assert_eq!(leading(&world, &party).await, Leading::Old);
    {
        // The customer spent in the old system since the files were made.
        let mut sides = world.systems.state.lock().unwrap();
        sides.old_down = false;
        sides.old_stands.balances = vec![money("KWD", 300)];
    }
    world.module.drive(&mut world.context()).await.unwrap();
    assert_eq!(switch(&world, &party).await, Err("WLT-2609".into()));
    {
        let mut sides = world.systems.state.lock().unwrap();
        assert!(sides.old_accepts && !sides.new_accepts && sides.held.is_empty());
        sides.old_stands.balances = vec![money("KWD", 500)];
    }
    assert_eq!(
        switch(&world, &party).await.unwrap()["state"],
        "new_leading"
    );
    assert_eq!(leading(&world, &party).await, Leading::New);
    assert_eq!(switch(&world, &party).await, Err("WLT-2614".into()));
    {
        let sides = world.systems.state.lock().unwrap();
        assert!(!sides.old_accepts && sides.new_accepts && !sides.both);
        assert_eq!(sides.held, [money("KWD", 200)]);
    }
    let asked = world
        .ask(APPROVER, "RollbackRun", json!({"runId": run}))
        .await;
    assert_eq!(asked, Err("WLT-2608".into()));
    // No secret of the old system is taken: a file with one is not read.
    let secrets = PEOPLE.replace("evidence", "pin");
    let run = world.checked("test", &[("person", &secrets)], &[]).await;
    assert_eq!(world.shown(&run).await["state"], "prepared");
}

// Verifies: MIG-066, MIG-067.
// Example: MIG-066/a.
#[tokio::test]
async fn the_way_back_needs_the_old_system_to_confirm_the_movements() {
    let (world, _, party) = taken_over().await;
    let id = json!({"partyId": party});
    switch(&world, &party).await.unwrap();
    {
        let mut sides = world.systems.state.lock().unwrap();
        sides.movements = vec![Movement {
            reference: "m1".into(),
            amount: money("KWD", -5),
        }];
        sides.old_down = true;
    }
    let asked = world.ask(APPROVER, "GoBack", id.clone()).await;
    assert_eq!(asked, Err("WLT-2610".into()));
    assert_eq!(leading(&world, &party).await, Leading::New);
    assert!(world.systems.state.lock().unwrap().new_accepts);
    world.systems.state.lock().unwrap().old_down = false;
    world.ok(APPROVER, "GoBack", id.clone()).await;
    assert_eq!(leading(&world, &party).await, Leading::Old);
    {
        let sides = world.systems.state.lock().unwrap();
        assert_eq!(sides.delivered.len(), 1);
        assert!(sides.old_accepts && !sides.new_accepts && !sides.both);
    }
    // After the period the old system is closed and there is no way back.
    switch(&world, &party).await.unwrap();
    world.sql("UPDATE migration.switch SET back_until_ms = 1");
    let asked = world.ask(APPROVER, "GoBack", id.clone()).await;
    assert_eq!(asked, Err("WLT-2610".into()));
    world.module.drive(&mut world.context()).await.unwrap();
    assert_eq!(
        world.db.ask("SELECT state FROM migration.switch"),
        "closed_old"
    );
}

// Verifies: MIG-068.
#[tokio::test]
async fn the_end_of_the_old_app_is_announced_long_enough_before_or_not_at_all() {
    let world = World::new().await;
    let now = world
        .db
        .ask("SELECT (extract(epoch FROM now()) * 1000)::bigint");
    let now: i64 = now.parse().unwrap();
    let in_days = |days: i64| Instant::from_unix_millis(now + days * 86_400_000).unwrap();
    for (days, announced) in [(30, 0), (90, 1), (90, 1)] {
        let end = if announced == 0 {
            in_days(days)
        } else {
            in_days(90)
        };
        *world.settings.end.lock().unwrap() = Some(end);
        world.module.drive(&mut world.context()).await.unwrap();
        assert_eq!(world.systems.state.lock().unwrap().announced, announced);
    }
}
