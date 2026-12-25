// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Launch in waves, attacked: no list, one person, a bad figure, another clock, another
//! institution, two at once.

use std::sync::atomic::Ordering;

use kit_ids::{CellId, Clock};
use kit_money::Instant;
use serde_json::json;

use crate::systems::good;
use crate::world::{APPROVER, FINANCE, HOME, PREPARER, World};

const OTHER_CELL: &str = "cel_01jv000000e00800000000000d";

pub(crate) async fn drive(world: &World) {
    world.module.drive(&mut world.context()).await.unwrap();
}

/// Signs every point of the checklist.
pub(crate) async fn sign_list(world: &World) {
    let proof = "a".repeat(64);
    for no in 1..=50 {
        let request = json!({"point": format!("point_{no}"), "proofHash": proof});
        world.ok(PREPARER, "SignLaunchPoint", request).await;
    }
}

pub(crate) async fn plan(world: &World, number: u32, share: u32) {
    let request = json!({"number": number, "sharePpm": share});
    world.ok(APPROVER, "PlanWave", request).await;
}

pub(crate) async fn advance(world: &World, number: u32) -> Result<String, String> {
    let answer = world
        .ask(APPROVER, "AdvanceWave", json!({"number": number}))
        .await?;
    Ok(answer["wave"]["state"].as_str().unwrap().to_owned())
}

/// Lets the shortest time of a wave pass, in the database.
pub(crate) fn days_pass(world: &World, number: u32, days: u32) {
    world.sql(&format!(
        "ALTER TABLE migration.wave DISABLE TRIGGER guard_wave;
         UPDATE migration.wave SET since = since - interval '{days} days' WHERE number = {number};
         ALTER TABLE migration.wave ENABLE TRIGGER guard_wave"
    ));
}

/// Wave 1 planned, the list signed and the figures read.
async fn ready() -> World {
    let world = World::new().await;
    plan(&world, 1, 0).await;
    plan(&world, 2, 0).await;
    sign_list(&world).await;
    drive(&world).await;
    world
}

fn states(world: &World) -> String {
    world
        .db
        .ask("SELECT string_agg(state, ',' ORDER BY number) FROM migration.wave")
}

// Verifies: MIG-070, MIG-077.
#[tokio::test]
async fn a_wave_opens_only_with_its_signed_list_two_persons_and_the_wave_before() {
    let world = World::new().await;
    plan(&world, 1, 0).await;
    plan(&world, 2, 0).await;
    drive(&world).await;
    assert_eq!(advance(&world, 1).await, Err("WLT-2611".into()));
    // Only the responsible role signs a point.
    let roles = world.settings.roles.lock().unwrap().clone();
    *world.settings.roles.lock().unwrap() = vec!["marketing".into()];
    let request = json!({"point": "point_1", "proofHash": "a".repeat(64)});
    let refused = world
        .ask(PREPARER, "SignLaunchPoint", request.clone())
        .await;
    assert_eq!(refused, Err("WLT-0005".into()));
    *world.settings.roles.lock().unwrap() = roles;
    // Nobody signs for an institution that is not the one served, or not known.
    for other in [CellId::parse(OTHER_CELL).ok(), None] {
        *world.settings.institution.lock().unwrap() = other;
        let refused = world
            .ask(PREPARER, "SignLaunchPoint", request.clone())
            .await;
        assert_eq!(refused, Err("WLT-0005".into()));
    }
    *world.settings.institution.lock().unwrap() = CellId::parse(HOME).ok();
    sign_list(&world).await;
    // A list signed for another institution opens nothing.
    world.sql(&format!(
        "ALTER TABLE migration.launch_signature DISABLE TRIGGER USER;
         UPDATE migration.launch_signature SET institution = '{OTHER_CELL}' WHERE point = 'point_7';
         ALTER TABLE migration.launch_signature ENABLE TRIGGER USER"
    ));
    assert_eq!(advance(&world, 1).await, Err("WLT-2611".into()));
    let listed = world
        .ok(APPROVER, "GetLaunchList", json!({"pageSize": 10}))
        .await;
    assert_ne!(listed["points"][6]["signed"], true);
    assert_eq!(listed["points"][0]["signed"], true);
    let request = json!({"point": "point_7", "proofHash": "b".repeat(64)});
    world.ok(PREPARER, "SignLaunchPoint", request).await;
    world.alone.store(true, Ordering::SeqCst);
    assert_eq!(advance(&world, 1).await, Err("WLT-0012".into()));
    world.alone.store(false, Ordering::SeqCst);
    assert_eq!(advance(&world, 2).await, Err("WLT-2611".into()));
    assert_eq!(states(&world), "planned,planned");
    assert_eq!(advance(&world, 1).await, Ok("open".into()));
    assert_eq!(advance(&world, 2).await, Err("WLT-2611".into()));
    assert_eq!(states(&world), "open,planned");
}

// Verifies: MIG-070, MIG-072, MIG-077.
#[tokio::test]
async fn the_role_of_the_module_cannot_open_end_or_sign_past_the_rules() {
    let world = World::new().await;
    plan(&world, 1, 0).await;
    let refused = |statement: &str| {
        let done = world.as_module(statement);
        assert!(done.is_err(), "{statement}: {done:?}");
    };
    refused("UPDATE migration.wave SET state = 'open'");
    refused("UPDATE migration.wave SET state = 'done'");
    refused("UPDATE migration.wave SET min_days = 1");
    refused("UPDATE migration.wave SET success_min_ppm = 1");
    refused(
        "INSERT INTO migration.wave_decision (wave, action, by_staff, second_staff, role)
         VALUES (1, 'open', 'a', 'a', 'r')",
    );
    refused(
        "INSERT INTO migration.launch_signature (institution, point, role, proof_hash, signed_by)
         VALUES ('c', 'point_1', 'marketing', repeat('a', 64), 'a')",
    );
    refused("DELETE FROM migration.launch_point");
    refused(
        "INSERT INTO migration.launch_point (no, point, role, from_wave)
         VALUES (99, 'p', 'r', 1)",
    );
    sign_list(&world).await;
    drive(&world).await;
    // Signed list and good figures, but no decision of two.
    refused("UPDATE migration.wave SET state = 'open'");
    assert_eq!(advance(&world, 1).await, Ok("open".into()));
    refused("UPDATE migration.wave SET state = 'done'");
    refused("UPDATE migration.wave SET since = now() - interval '1 year', state = 'done'");
    world
        .ok(APPROVER, "StopRollout", json!({"number": 1}))
        .await;
    refused("UPDATE migration.rollout SET halted = false");
    assert_eq!(states(&world), "stopped");
}

// Verifies: MIG-072.
// Example: MIG-072/a.
#[tokio::test]
async fn a_wave_ends_only_after_its_shortest_time_and_with_good_figures() {
    let world = ready().await;
    advance(&world, 1).await.unwrap();
    assert_eq!(advance(&world, 1).await, Err("WLT-2611".into()));
    // Another clock in the program changes nothing: the time is that of the database.
    let later = world.clock.now().unix_millis() + 100 * 86_400_000;
    world.clock.set(Instant::from_unix_millis(later).unwrap());
    assert_eq!(advance(&world, 1).await, Err("WLT-2611".into()));
    days_pass(&world, 1, 14);
    // Unknown is not good: figures that are not told, or old ones.
    world.systems.state.lock().unwrap().figures = Some(migration::Figures {
        success_ppm: None,
        ..good()
    });
    drive(&world).await;
    assert_eq!(advance(&world, 1).await, Err("WLT-2611".into()));
    world.systems.state.lock().unwrap().figures = Some(good());
    drive(&world).await;
    world.sql(
        "ALTER TABLE migration.reading DISABLE TRIGGER USER;
         UPDATE migration.reading SET taken_at = now() - interval '6 minutes';
         ALTER TABLE migration.reading ENABLE TRIGGER USER",
    );
    world.systems.state.lock().unwrap().figures = None;
    drive(&world).await;
    assert_eq!(advance(&world, 1).await, Err("WLT-2611".into()));
    // Not stopped: nothing is known to be past a limit.
    assert_eq!(states(&world), "open,planned");
    world.systems.state.lock().unwrap().figures = Some(good());
    drive(&world).await;
    assert_eq!(advance(&world, 1).await, Ok("done".into()));
    assert_eq!(advance(&world, 1).await, Err("WLT-2611".into()));
}

// Verifies: MIG-073, MIG-074.
// Example: MIG-073/a.
#[tokio::test]
async fn a_passed_limit_or_a_person_stops_and_only_two_with_good_figures_resume() {
    let world = ready().await;
    advance(&world, 1).await.unwrap();
    world.systems.state.lock().unwrap().figures = Some(migration::Figures {
        success_ppm: Some(940_000),
        ..good()
    });
    drive(&world).await;
    assert_eq!(states(&world), "stopped,planned");
    assert_eq!(
        world.systems.state.lock().unwrap().alerts,
        [(1, "success_rate".to_owned())]
    );
    let told =
        "SELECT count(*) FROM migration.kit_outbox WHERE kind = 'migration.rolloutStopped.v1'";
    assert_eq!(world.db.ask(told), "1");
    drive(&world).await;
    assert_eq!(world.systems.state.lock().unwrap().alerts.len(), 1);
    assert_eq!(world.db.ask(told), "1");
    let one = json!({"number": 1});
    let refused = world.ask(APPROVER, "ResumeRollout", one.clone()).await;
    assert_eq!(refused, Err("WLT-2611".into()));
    world.systems.state.lock().unwrap().figures = Some(good());
    drive(&world).await;
    assert_eq!(
        states(&world),
        "stopped,planned",
        "figures alone resume nothing"
    );
    let other = world
        .ask(APPROVER, "ResumeRollout", json!({"number": 2}))
        .await;
    assert!(other.is_err());
    days_pass(&world, 1, 20);
    world.ok(APPROVER, "ResumeRollout", one.clone()).await;
    // The shortest time counts anew after a stop.
    assert_eq!(advance(&world, 1).await, Err("WLT-2611".into()));
    days_pass(&world, 1, 14);
    assert_eq!(advance(&world, 1).await, Ok("done".into()));
    // Between two waves a person stops too, and the next does not open.
    let stopped = world.ok(FINANCE, "StopRollout", one.clone()).await;
    assert_eq!(stopped["wave"]["state"], "done");
    assert_eq!(advance(&world, 2).await, Err("WLT-2611".into()));
    world.ok(APPROVER, "ResumeRollout", one).await;
    assert_eq!(advance(&world, 2).await, Ok("open".into()));
}

// Verifies: MIG-070.
#[tokio::test(flavor = "multi_thread")]
async fn two_who_open_two_waves_at_once_open_one() {
    let world = ready().await;
    let (first, second) = tokio::join!(advance(&world, 1), advance(&world, 2));
    assert_eq!(first, Ok("open".into()));
    assert_eq!(second, Err("WLT-2611".into()));
    let (first, second) = tokio::join!(advance(&world, 1), advance(&world, 1));
    assert!(first.is_err() && second.is_err());
    assert_eq!(states(&world), "open,planned");
}

// Verifies: MIG-071.
#[tokio::test]
async fn a_share_is_never_larger_than_the_table_and_an_opened_wave_is_not_planned_again() {
    let world = ready().await;
    for (number, share) in [(3, 10_001), (3, 0), (1, 5), (7, 1_000_001), (8, 1)] {
        let request = json!({"number": number, "sharePpm": share});
        let refused = world.ask(APPROVER, "PlanWave", request).await;
        assert_eq!(refused, Err("WLT-0002".into()), "{number} {share}");
    }
    advance(&world, 1).await.unwrap();
    let request = json!({"number": 1, "sharePpm": 0});
    let refused = world.ask(APPROVER, "PlanWave", request).await;
    assert_eq!(refused, Err("WLT-2611".into()));
    let listed = world
        .ok(APPROVER, "ListWaves", json!({"pageSize": 1}))
        .await;
    assert_eq!(listed["waves"][0]["state"], "open");
    let cursor = listed["nextCursor"].clone();
    let next = world
        .ok(APPROVER, "ListWaves", json!({"cursor": cursor}))
        .await;
    assert_eq!(next["waves"][0]["number"], 2);
}
