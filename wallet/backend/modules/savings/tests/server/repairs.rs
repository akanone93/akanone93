// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Old quotes, the handover at full age and stops of the changes of a goal.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use kit_ids::{PartyId, SavingsId};
use savings::AtSubmission;
use serde_json::json;

use crate::outside::{ME, OTHER, party, wallet, xaf};
use crate::world::{World, money};

fn submission(goal: &str, actor: &str, units: i64, out: bool) -> AtSubmission {
    AtSubmission {
        goal: SavingsId::parse(goal).unwrap(),
        actor: party(actor),
        wallet: wallet("01"),
        amount: xaf(units),
        out,
    }
}

async fn holds(world: &World, ask: AtSubmission) -> Result<(), String> {
    let mut context = world.context();
    let done = world.module.goal_movement_holds(&mut context, ask).await;
    done.map_err(|refused| match kit_contract::Halted::from(refused) {
        kit_contract::Halted::Refused(refused) => refused.failure.code().to_string(),
        kit_contract::Halted::Unknown(_) => "unknown".to_owned(),
    })
}

// Verifies: SAV-010, SAV-012.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_quote_never_passes_a_new_lock_or_a_closed_goal() {
    let world = World::new().await;
    let (goal, pot) = world.goal(1, json!({})).await;
    world.fill(&pot, 500);
    let out = submission(&goal, ME, 500, true);
    assert_eq!(holds(&world, out).await, Ok(()));
    let more = holds(&world, submission(&goal, ME, 501, true)).await;
    assert!(more.is_err());
    assert!(
        holds(&world, submission(&goal, OTHER, 1, true))
            .await
            .is_err()
    );
    let lock = json!({"goalId": goal, "lockUntil": "2027-07-01"});
    world.me("UpdateGoal", 2, lock).await.unwrap();
    assert_eq!(holds(&world, out).await, Err("WLT-2001".to_owned()));
    assert_eq!(holds(&world, submission(&goal, ME, 1, false)).await, Ok(()));
    world.fill(&pot, -500);
    let by_id = json!({"goalId": goal});
    world.me("CloseGoal", 3, by_id).await.unwrap();
    let late = holds(&world, submission(&goal, ME, 1, false)).await;
    assert_eq!(late, Err("WLT-0004".to_owned()));
}

// Verifies: SAV-067. Example: SAV-067/a.
#[tokio::test(flavor = "multi_thread")]
async fn at_full_age_the_guardian_loses_the_goal_and_the_holder_gets_it() {
    let world = World::new().await;
    let pair = (ME.to_owned(), OTHER.to_owned());
    world.module.outside().state().wards.insert(pair);
    let child = json!({"holderPartyId": OTHER, "lockUntil": "2027-07-01"});
    let (goal, pot) = world.goal(1, child).await;
    let by_id = json!({"goalId": goal});
    let change = json!({"goalId": goal, "floor": money(5)});
    let by_child = world.stranger("UpdateGoal", 2, change.clone()).await;
    assert_eq!(by_child, Err("WLT-0004".to_owned()));
    world.me("UpdateGoal", 3, change.clone()).await.unwrap();
    world.fill(&pot, 100);
    let mut old = submission(&goal, ME, 100, false);
    old.wallet = wallet("01");
    assert_eq!(holds(&world, old).await, Ok(()));
    let mut context = world.context();
    let holder: PartyId = party(OTHER);
    for _ in 0..2 {
        world
            .module
            .holder_of_age(&mut context, holder)
            .await
            .unwrap();
    }
    assert_eq!(holds(&world, old).await, Err("WLT-0004".to_owned()));
    assert_eq!(
        world.me("UpdateGoal", 4, change.clone()).await,
        Err("WLT-0004".to_owned())
    );
    let shown = world.stranger("GetGoal", 5, by_id.clone()).await.unwrap();
    assert_eq!(shown["goal"].get("controllerPartyId"), None);
    assert_eq!(shown["goal"]["lockUntil"], "2027-07-01");
    world.stranger("UpdateGoal", 6, change).await.unwrap();

    // The guardian was told of the goal while it was theirs, and is told nothing more.
    let told = |kind: &str| {
        let asked = "SELECT data::jsonb->'partyIds' FROM savings.kit_outbox WHERE kind = ";
        let told = world.db.ask(&format!("{asked}'savings.{kind}.v1'"));
        serde_json::from_str::<std::collections::BTreeSet<String>>(&told).unwrap()
    };
    assert_eq!(told("goalCreated"), [ME, OTHER].map(str::to_owned).into());
    let exit = world.stranger("RequestEmergencyExit", 7, by_id).await;
    exit.unwrap();
    assert_eq!(told("exitRequested"), [OTHER.to_owned()].into());
}

// Verifies: SAV-010, SAV-011.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "a stop is a task that ends by itself"
)]
async fn a_stop_at_any_step_of_a_change_leaves_one_effect() {
    let calls = [
        ("UpdateGoal", json!({"lockUntil": "2027-08-01"}), false),
        ("RequestEmergencyExit", json!({}), true),
        ("CancelEmergencyExit", json!({}), false),
    ];
    for (name, extra, approve) in calls {
        for step in 1.. {
            let world = Arc::new(World::new().await);
            let (goal, _) = world.goal(1, json!({"lockUntil": "2027-07-01"})).await;
            let mut request = extra.clone();
            request["goalId"] = json!(goal);
            let send = move |world: Arc<World>, request: serde_json::Value| async move {
                if approve {
                    world.approved(name, 2, request).await
                } else {
                    world.me(name, 2, request).await
                }
            };
            world.stop.0.store(step, Ordering::SeqCst);
            let stopped = tokio::spawn(send(world.clone(), request.clone()))
                .await
                .is_err();
            world.stop.0.store(0, Ordering::SeqCst);
            let first = send(world.clone(), request.clone()).await.unwrap();
            assert_eq!(send(world.clone(), request).await.unwrap(), first);
            let rows = "SELECT count(*) FROM savings.request WHERE operation = ";
            assert_eq!(world.db.ask(&format!("{rows}'{name}'")), "1");
            if !stopped {
                assert!(step > 1, "{name} has boundaries");
                break;
            }
        }
    }
}
