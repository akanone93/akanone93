// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Launch in waves, attacked: no list, one person, a bad figure, another clock, another
//! institution, two at once.

use std::sync::atomic::Ordering;

use kit_ids::{CellId, Clock};
use kit_money::Instant;
use migration::{Cohort, Progress};
use serde_json::json;

use crate::flow::{FILES, totals};
use crate::systems::good;
use crate::world::{APPROVER, FINANCE, HOME, PREPARER, World};

const OTHER_CELL: &str = "cel_01jv000000e00800000000000d";

pub(crate) async fn drive(world: &World) {
    world.module.drive(&mut world.context()).await.unwrap();
}

/// Customers taken over, and the first of them; no wave is planned.
async fn taken_over_closed() -> (World, String, String) {
    let world = World::new().await;
    let run = world.approved(&FILES, &totals()).await;
    world.live.state.lock().unwrap().safeguarded = totals().to_vec();
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    let party = world.db.ask(
        "SELECT target FROM migration.imported WHERE object_type = 'person' ORDER BY line LIMIT 1",
    );
    (world, run, party)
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

/// The last wave open to everybody with fresh figures, past the rules.
pub(crate) fn open_to_all(world: &World) {
    world.sql(
        "ALTER TABLE migration.wave DISABLE TRIGGER guard_wave;
         INSERT INTO migration.wave (number, institution, state, share_ppm, min_days,
             success_min_ppm, crash_max_ppm, complaints_max_ppm, support_max_ppm, since, opened_at)
         VALUES (7, 'by-hand', 'open', 1000000, 30, 970000, 10000, 5000, 80000, now(), now());
         ALTER TABLE migration.wave ENABLE TRIGGER guard_wave;
         INSERT INTO migration.reading (taken_at, money_differences, high_incidents, success_ppm,
             crash_ppm, complaints_ppm, support_ppm) VALUES (now(), 0, 0, 990000, 0, 0, 0)",
    );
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

async fn switch(world: &World, by: &str, party: &str) -> Result<(), String> {
    let request = json!({"partyId": party});
    world.ask(by, "StartSwitch", request).await.map(drop)
}

/// The place of a party, as the database holds it.
fn place(world: &World, party: &str) -> String {
    world.db.ask(&format!(
        "SELECT region || '/' || slot FROM migration.member WHERE party_id = '{party}'"
    ))
}

fn set_slot(world: &World, party: &str, slot: u32) {
    world.sql(&format!(
        "ALTER TABLE migration.member DISABLE TRIGGER guard_member;
         UPDATE migration.member SET slot = {slot} WHERE party_id = '{party}';
         ALTER TABLE migration.member ENABLE TRIGGER guard_member"
    ));
}

/// Opens and ends the waves 1 and 2, then opens wave 3 for one in a hundred.
async fn to_wave_three(world: &World) {
    plan(world, 3, 10_000).await;
    days_pass(world, 1, 14);
    drive(world).await;
    advance(world, 1).await.unwrap();
    advance(world, 2).await.unwrap();
    days_pass(world, 2, 14);
    advance(world, 2).await.unwrap();
    advance(world, 3).await.unwrap();
}

// Verifies: MIG-070, MIG-071, MIG-073.
// Example: MIG-073/a.
#[tokio::test]
async fn only_a_customer_whose_wave_is_open_switches_whoever_asks() {
    let (world, _, party) = taken_over_closed().await;
    let region = |name: &str, cohort| {
        let mut sides = world.systems.state.lock().unwrap();
        sides.members.insert(party.clone(), (name.into(), cohort));
    };
    let off = Err("WLT-0013".to_owned());
    assert_eq!(
        switch(&world, APPROVER, &party).await,
        off,
        "no wave at all"
    );
    let first_place = place(&world, &party);
    assert!(first_place.starts_with("r1/"));
    plan(&world, 1, 0).await;
    plan(&world, 2, 0).await;
    sign_list(&world).await;
    drive(&world).await;
    advance(&world, 1).await.unwrap();
    region("r2", Cohort::Other);
    assert_eq!(switch(&world, APPROVER, &party).await, off);
    assert_eq!(place(&world, &party), first_place, "a region moves nobody");
    set_slot(&world, &party, 10_000);
    to_wave_three(&world).await;
    assert_eq!(
        switch(&world, APPROVER, &party).await,
        off,
        "one past the share"
    );
    let begin =
        format!("UPDATE migration.switch SET state = 'switching' WHERE party_id = '{party}'");
    world.sql(&format!(
        "INSERT INTO migration.switch (party_id, row_id, state, since_ms)
         VALUES ('{party}', gen_random_uuid(), 'old_leading', 1)"
    ));
    assert!(world.as_module(&begin).is_err(), "the database refuses too");
    world.sql(
        "ALTER TABLE migration.switch DISABLE TRIGGER USER;
         ALTER TABLE migration.switch ENABLE TRIGGER USER",
    );
    set_slot(&world, &party, 9_999);
    // A stopped rollout and figures that nobody read let nobody in.
    world
        .ok(APPROVER, "StopRollout", json!({"number": 3}))
        .await;
    assert_eq!(switch(&world, APPROVER, &party).await, off);
    world
        .ok(APPROVER, "ResumeRollout", json!({"number": 3}))
        .await;
    world.sql(
        "ALTER TABLE migration.reading DISABLE TRIGGER USER;
         UPDATE migration.reading SET taken_at = now() - interval '6 minutes';
         ALTER TABLE migration.reading ENABLE TRIGGER USER",
    );
    assert_eq!(switch(&world, APPROVER, &party).await, off);
    drive(&world).await;
    let invited = world.systems.state.lock().unwrap().invited.clone();
    let notice = invited
        .iter()
        .find(|n| n.party.to_string() == party)
        .unwrap();
    let mut context = world.context();
    for (code, ours) in [(notice.check_code.as_str(), true), ("0000000000", false)] {
        let found = world
            .module
            .notice_is_ours(&mut context, notice.party, notice.wave, code)
            .await;
        assert_eq!(found.unwrap(), ours);
    }
}

// Verifies: MIG-073, MIG-074.
#[tokio::test]
async fn a_stop_throws_out_nobody_who_switched() {
    let (world, _, party) = taken_over_closed().await;
    open_to_all(&world);
    switch(&world, APPROVER, &party).await.unwrap();
    world
        .ok(APPROVER, "StopRollout", json!({"number": 7}))
        .await;
    drive(&world).await;
    let states = "SELECT state || ',' || wave FROM migration.switch";
    assert_eq!(world.db.ask(states), "new_leading,7");
}

// Verifies: MIG-075.
#[tokio::test]
async fn the_deciding_roles_get_one_report_a_day_after_the_last_wave() {
    let world = World::new().await;
    open_to_all(&world);
    drive(&world).await;
    drive(&world).await;
    assert_eq!(world.systems.state.lock().unwrap().reports.len(), 1);
    world.sql(
        "ALTER TABLE migration.wave DISABLE TRIGGER guard_wave;
         UPDATE migration.wave SET state = 'done', done_at = now() - interval '31 days';
         ALTER TABLE migration.wave ENABLE TRIGGER guard_wave",
    );
    let past = "SELECT count(*) FROM migration.hypercare";
    world.sql(
        "ALTER TABLE migration.hypercare DISABLE TRIGGER USER;
         DELETE FROM migration.hypercare;
         ALTER TABLE migration.hypercare ENABLE TRIGGER USER",
    );
    drive(&world).await;
    assert_eq!(world.db.ask(past), "0", "the period is over");
}
