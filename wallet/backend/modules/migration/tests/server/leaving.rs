// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Change of mode and leaving, attacked: open money and one unit of difference, an export
//! opened by the wrong receiver or with a missing part, a deletion before its time.

use std::sync::Arc;

use kit_ids::{Clock, MigrationRunId, StaffId};
use kit_money::Instant;
use migration::{MANIFEST, PortError, open_export, verify_export};
use serde_json::json;
use tokio::task::JoinSet;

use crate::waves::drive;
use crate::world::{APPROVER, FINANCE, INSTITUTION_KEY, PREPARER, World, money};

type Parts = Vec<(String, Vec<u8>)>;

async fn export(world: &World) -> Result<String, String> {
    let request = json!({"scope": "all"});
    let answer = world.ask(APPROVER, "StartFullExport", request).await?;
    Ok(answer["exportId"].as_str().unwrap().to_owned())
}

async fn delete(world: &World, export: &str) -> Result<String, String> {
    let request = json!({"exportId": export});
    let answer = world.ask(APPROVER, "ConfirmDeletion", request).await?;
    Ok(answer["state"].as_str().unwrap().to_owned())
}

fn handed(world: &World) -> Parts {
    let sides = world.systems.state.lock().unwrap();
    sides.leaving.handed.clone().into_iter().collect()
}

fn set(world: &World, change: impl FnOnce(&mut crate::systems::Leaving)) {
    change(&mut world.systems.state.lock().unwrap().leaving);
}

async fn record(world: &World, export: &str) -> migration::ExportRecord {
    let mut context = world.context();
    let found = world.module.export_record(&mut context, export).await;
    found.unwrap().unwrap()
}

// Verifies: MIG-081.
#[tokio::test]
async fn a_full_export_is_whole_and_sealed_for_the_institution() {
    let world = World::new().await;
    let request = json!({"scope": "all"});
    world.alone.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(export(&world).await, Err("WLT-0012".into()));
    world
        .alone
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let part = world
        .ask(APPROVER, "StartFullExport", json!({"scope": "person"}))
        .await;
    assert_eq!(part, Err("WLT-0002".into()));
    let receiver = world.settings.recipient.lock().unwrap().take();
    assert_eq!(export(&world).await, Err("WLT-0013".into()));
    *world.settings.recipient.lock().unwrap() = receiver;
    for (case, code) in [(0, "WLT-0010"), (1, "WLT-0010"), (2, "WLT-2607")] {
        set(&world, |l| {
            l.uncounted = (case == 0).then_some("audit");
            l.cut = (case == 1).then_some("wallet");
            l.wrong_sums = (case == 2).then_some("journal");
        });
        let refused = world
            .ask(APPROVER, "StartFullExport", request.clone())
            .await;
        assert_eq!(refused, Err(code.into()), "{case}");
    }
    set(&world, |l| l.wrong_sums = None);
    let finished = "SELECT count(*) FROM migration.export WHERE state <> 'started'";
    assert_eq!(world.db.ask(finished), "0");
    let id = export(&world).await.unwrap();
    let parts = handed(&world);
    assert_eq!(parts.len(), 24);
    assert_eq!(verify_export(&INSTITUTION_KEY, &id, &parts), Ok(()));
    assert_eq!(verify_export(&[8; 32], &id, &parts), Err("receiver"));
    let other = "00000000-0000-4000-8000-000000000009";
    assert_eq!(
        verify_export(&INSTITUTION_KEY, other, &parts),
        Err("receiver")
    );
    let lacking: Parts = parts.iter().filter(|p| p.0 != "journal").cloned().collect();
    assert_eq!(
        verify_export(&INSTITUTION_KEY, &id, &lacking),
        Err("missing")
    );
    let lacking: Parts = parts.iter().filter(|p| p.0 != MANIFEST).cloned().collect();
    assert_eq!(
        verify_export(&INSTITUTION_KEY, &id, &lacking),
        Err("manifest")
    );
    let mut swapped = parts.clone();
    let journal = parts.iter().find(|p| p.0 == "journal").unwrap().1.clone();
    swapped.iter_mut().find(|p| p.0 == "audit").unwrap().1 = journal;
    assert_eq!(
        verify_export(&INSTITUTION_KEY, &id, &swapped),
        Err("changed")
    );
    let mut more = parts.clone();
    more.push(("extra".into(), Vec::new()));
    assert_eq!(verify_export(&INSTITUTION_KEY, &id, &more), Err("unlisted"));
    let manifest = parts.iter().find(|p| p.0 == MANIFEST).unwrap();
    let manifest = open_export(&INSTITUTION_KEY, &id, MANIFEST, &manifest.1).unwrap();
    let listed: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    assert_eq!(listed["files"][0]["records"], 2);
    assert_eq!(listed["files"][0]["sums"][0]["minorUnits"], "5");
    assert!(
        parts
            .iter()
            .all(|p| !p.1.windows(7).any(|w| w == b"id,name"))
    );
    let kept = record(&world, &id).await;
    assert_eq!(kept.state, "delivered");
    assert_eq!(kept.manifest_hash.len(), 64);
}

// Verifies: MIG-081.
#[tokio::test]
async fn an_export_that_was_cut_off_goes_on_and_is_told_when_late() {
    let world = World::new().await;
    set(&world, |l| l.not_taken = Some("card"));
    assert!(export(&world).await.is_err());
    let driven = world.module.drive(&mut world.context()).await.unwrap();
    assert_eq!(driven.overdue, Vec::<String>::new());
    world.sql(
        "ALTER TABLE migration.export DISABLE TRIGGER guard_export;
         UPDATE migration.export SET due_at = now() - interval '1 day';
         ALTER TABLE migration.export ENABLE TRIGGER guard_export",
    );
    let driven = world.module.drive(&mut world.context()).await.unwrap();
    assert_eq!(driven.overdue.len(), 1);
    set(&world, |l| l.not_taken = None);
    drive(&world).await;
    assert_eq!(record(&world, &driven.overdue[0]).await.state, "delivered");
}

// Verifies: MIG-082.
// Example: MIG-082/a.
#[tokio::test]
async fn nothing_is_erased_before_confirmation_retention_and_two_persons() {
    let world = World::new().await;
    let past = Instant::from_unix_millis(1_000).unwrap();
    let later = world.clock.now().unix_millis() + 3_650 * 86_400_000;
    let later = Instant::from_unix_millis(later).unwrap();
    set(&world, |l| {
        l.not_taken = Some(MANIFEST);
        l.confirmation = Some("c".repeat(64));
        l.retention = Some(past);
    });
    assert!(export(&world).await.is_err());
    let unfinished = world.db.ask("SELECT id FROM migration.export");
    assert_eq!(delete(&world, &unfinished).await, Err("WLT-2613".into()));
    set(&world, |l| l.not_taken = None);
    let id = export(&world).await.unwrap();
    let refused = Err("WLT-2613".to_owned());
    set(&world, |l| l.confirmation = None);
    assert_eq!(
        delete(&world, &id).await,
        refused,
        "no written confirmation"
    );
    set(&world, |l| {
        l.confirmation = Some("c".repeat(64));
        l.retention = None;
    });
    assert_eq!(delete(&world, &id).await, refused, "retention not known");
    set(&world, |l| l.retention = Some(later));
    // A clock of the program that runs ahead ends no retention.
    world
        .clock
        .set(Instant::from_unix_millis(later.unix_millis() + 1).unwrap());
    assert_eq!(delete(&world, &id).await, refused, "retention runs");
    set(&world, |l| {
        l.retention = Some(past);
        l.moving = true;
    });
    assert_eq!(delete(&world, &id).await, refused, "money still moves");
    set(&world, |l| l.moving = false);
    world.alone.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(delete(&world, &id).await, Err("WLT-0012".into()));
    world
        .alone
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let by_role = |statement: &str| {
        let done = world.as_module(statement);
        assert!(done.is_err(), "{statement}: {done:?}");
    };
    by_role("UPDATE migration.export SET state = 'deleted', erased = 0 WHERE state = 'delivered'");
    by_role(
        "UPDATE migration.export SET state = 'confirmed', confirmation_hash = repeat('a', 64),
         confirmed_by = 'a', second_by = 'b', retention_until = now() + interval '1 day'
         WHERE state = 'delivered'",
    );
    by_role(
        "UPDATE migration.export SET state = 'confirmed', confirmation_hash = repeat('a', 64),
         confirmed_by = 'a', second_by = 'a', retention_until = now() - interval '1 day'
         WHERE state = 'delivered'",
    );
    assert_eq!(world.systems.state.lock().unwrap().leaving.erased, 0);
    world.sql(
        "UPDATE migration.export SET state = 'confirmed', confirmation_hash = repeat('a', 64),
         confirmed_by = 'a', second_by = 'b', retention_until = now() - interval '1 day'
         WHERE state = 'delivered'",
    );
    set(&world, |l| l.retention = Some(later));
    drive(&world).await;
    assert_eq!(delete(&world, &id).await, refused, "retention made longer");
    let gate = "SELECT migration.may_switch('pty_01jv000000e00800000000000a')";
    assert_eq!(world.db.ask(gate), "f");
    assert_eq!(world.systems.state.lock().unwrap().leaving.erased, 0);
    set(&world, |l| l.retention = Some(past));
    assert_eq!(delete(&world, &id).await, Ok("deleted".into()));
    let kept = record(&world, &id).await;
    let certificate: serde_json::Value = serde_json::from_str(&kept.certificate).unwrap();
    assert_eq!(certificate["erasedObjects"], 41);
    assert_eq!(certificate["manifestSha256"], kept.manifest_hash);
    assert_eq!(certificate["confirmedBy"].as_array().unwrap().len(), 2);
    assert_eq!(delete(&world, &id).await, Ok("deleted".into()));
    assert_eq!(world.systems.state.lock().unwrap().leaving.erased, 1);
    by_role("UPDATE migration.export SET certificate = 'x'");
}

async fn mode_run(world: &World) -> MigrationRunId {
    let request = json!({"use": "mode_change", "environment": "live", "objectTypes": ["wallet"],
        "controlTotals": [{"currencyCode": "KWD", "minorUnits": "600"}]});
    let answer = world.ok(PREPARER, "StartRun", request).await;
    MigrationRunId::parse(answer["run"]["runId"].as_str().unwrap()).unwrap()
}

async fn change(world: &World, run: MigrationRunId) -> Result<(), String> {
    let first = StaffId::parse(APPROVER).unwrap();
    let second = StaffId::parse(FINANCE).unwrap();
    let mut context = world.context();
    let done = world
        .module
        .change_mode(&mut context, run, first, second)
        .await;
    done.map_err(|refusal| format!("{refusal:?}"))
}

fn wallets(amounts: &[i64]) -> Vec<(String, Vec<kit_money::Money>)> {
    amounts
        .iter()
        .enumerate()
        .map(|(at, minor)| (format!("w{at}"), vec![money("KWD", *minor)]))
        .collect()
}

// Verifies: MIG-080.
#[tokio::test]
async fn the_mode_changes_only_when_every_wallet_holds_the_same_and_nothing_is_open() {
    let world = World::new().await;
    let run = mode_run(&world).await;
    let same = wallets(&[100, 200, 300]);
    let with = |before: &[(String, Vec<kit_money::Money>)], after: Vec<_>, open: bool| {
        set(&world, |l| {
            l.before = before.to_vec();
            l.after = after;
            l.open_money = open;
        });
    };
    let cases = [
        ("open money", same.clone(), same.clone(), true),
        ("one unit", same.clone(), wallets(&[100, 200, 299]), false),
        ("a wallet less", same.clone(), wallets(&[100, 200]), false),
        (
            "a wallet more",
            same.clone(),
            wallets(&[100, 200, 300, 0]),
            false,
        ),
        ("nothing", Vec::new(), Vec::new(), false),
        (
            "not the control total",
            wallets(&[100]),
            wallets(&[100]),
            false,
        ),
    ];
    for (what, before, after, open) in cases {
        with(&before, after, open);
        let refused = change(&world, run).await.unwrap_err();
        assert!(refused.contains("WLT-2612"), "{what}: {refused}");
        let sides = world.systems.state.lock().unwrap();
        assert!(
            sides.leaving.frozen.is_empty() && sides.leaving.took_effect == 0,
            "{what}"
        );
    }
    let by_role = world.as_module("UPDATE migration.mode_change SET state = 'agreed'");
    assert!(by_role.is_err(), "{by_role:?}");
    // The one who prepared the run does not decide, and one person does not decide alone.
    let approver = StaffId::parse(APPROVER).unwrap();
    for second in [PREPARER, APPROVER] {
        let mut context = world.context();
        let second = StaffId::parse(second).unwrap();
        let done = world
            .module
            .change_mode(&mut context, run, approver, second)
            .await;
        assert!(done.is_err());
    }
    with(&same, same.clone(), false);
    // An unknown end of the change keeps the money still until a repeat tells.
    set(&world, |l| l.effect_fails = Some(PortError::Unknown));
    assert!(change(&world, run).await.is_err());
    assert_eq!(world.systems.state.lock().unwrap().leaving.frozen.len(), 1);
    set(&world, |l| l.effect_fails = None);
    change(&world, run).await.unwrap();
    change(&world, run).await.unwrap();
    let sides = world.systems.state.lock().unwrap();
    assert!(sides.leaving.frozen.is_empty() && sides.leaving.took_effect == 1);
    drop(sides);
    let state = "SELECT state FROM migration.mode_change";
    assert_eq!(world.db.ask(state), "in_effect");
}

// Verifies: MIG-080, VER-050.
#[tokio::test]
async fn a_change_of_mode_that_stops_at_any_step_ends_with_the_repeat() {
    let mut stopped = 0;
    for nth in 1.. {
        let mut world = World::new().await;
        let run = mode_run(&world).await;
        set(&world, |l| {
            l.before = wallets(&[100, 200, 300]);
            l.after = wallets(&[100, 200, 300]);
        });
        world.stop_at(nth);
        let world = Arc::new(world);
        let mut tasks = JoinSet::new();
        let stopping = world.clone();
        tasks.spawn(async move { change(&stopping, run).await });
        let ended = tasks.join_next().await.unwrap();
        if ended.is_ok() {
            break;
        }
        stopped += 1;
        // After its first step the change holds money still until it is done or given up.
        let moving = world
            .systems
            .state
            .lock()
            .unwrap()
            .leaving
            .frozen
            .is_empty();
        assert_eq!(moving, nth == 1, "{nth}");
        change(&world, run).await.unwrap();
        let sides = world.systems.state.lock().unwrap();
        assert!(sides.leaving.frozen.is_empty(), "{nth}");
        assert!((1..=2).contains(&sides.leaving.took_effect), "{nth}");
        drop(sides);
        let state = "SELECT state FROM migration.mode_change";
        assert_eq!(world.db.ask(state), "in_effect", "{nth}");
    }
    assert!(stopped >= 5, "{stopped}");
}

// Verifies: MIG-081, VER-050.
#[tokio::test]
async fn a_full_export_that_stops_at_any_step_is_whole_after_the_repeat() {
    let mut stopped = 0;
    for nth in 1.. {
        let mut world = World::new().await;
        world.stop_at(nth);
        let world = Arc::new(world);
        let mut tasks = JoinSet::new();
        let stopping = world.clone();
        tasks.spawn(async move { export(&stopping).await });
        let ended = tasks.join_next().await.unwrap();
        if ended.is_ok() {
            break;
        }
        stopped += 1;
        world.repeat();
        let id = export(&world).await.unwrap();
        assert_eq!(
            verify_export(&INSTITUTION_KEY, &id, &handed(&world)),
            Ok(())
        );
        assert_eq!(world.db.ask("SELECT count(*) FROM migration.export"), "1");
    }
    assert!(stopped >= 3, "{stopped}");
}
