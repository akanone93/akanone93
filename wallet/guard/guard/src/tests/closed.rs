// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The neighbours of the faults that a review found: the same mistake at another part, register,
//! operation or table.

use proofs::{Hash, Restriction, Scope, StaffContent, StaffKind, Word as _};

use super::bench::{Peer, id, noon, policy_content, text};
use super::decision::ready;
use super::staff::{PORTAL, assigned, credential, signed};
use super::stored::World;
use crate::decision::stops::Held;
use crate::refusal::GuardError::{GuardUnavailable, Stopped};
use crate::staff::entries::{EntryKind, StaffEntry, Taking};
use crate::staff::{RIGHTS, StaffList, When};
use crate::time::{HOUR, MINUTE, after, before};

// Verifies: GRD-001, GRD-002.
#[test]
fn a_stop_of_any_part_whose_word_is_used_refuses() {
    for scope in [
        Scope::Part(text("watch")),
        Scope::Part(text("connector")),
        Scope::Connector(text(super::bench::CONNECTOR)),
    ] {
        let (mut cell, _, request) = ready();
        cell.registers.stops.held = vec![Held {
            scope,
            restriction: Restriction::Stop,
            until: None,
        }];
        assert_eq!(cell.decide(&request).err(), Some(Stopped));
    }
}

// Verifies: GRD-014, GRD-016.
#[test]
fn an_end_of_a_right_held_only_by_the_ceremony_is_kept() {
    let cell = super::bench::Cell::new();
    let mut list = StaffList {
        credentials: (1..=2).map(credential).collect(),
        assigned: vec![assigned(2, RIGHTS)],
        ..StaffList::default()
    };
    let person: proofs::StaffId = id("stf", 1);
    let written = person.write();
    list.credentials[0].by_ceremony = true;
    list.credentials[0].staff.clone_from(&written);
    let when = When {
        now: noon(),
        day_begins: 0,
        origins: &cell.home.origins,
    };
    assert!(list.has(&written, RIGHTS, when));
    let mut entry = StaffEntry {
        kind: EntryKind::AssignmentEnd,
        staff: person,
        credential: None,
        public_key: None,
        rights: vec![RIGHTS.to_owned()],
        group: None,
        first_day: None,
        last_day: None,
        signatures: Vec::new(),
    };
    let content = StaffContent {
        kind: StaffKind::Access,
        op: text("staff.EndAssignment"),
        reference: text(&written),
        digest: Hash::of(entry.complete().unwrap().as_bytes()),
        effect: proofs::Effect::Tightens,
        amount: None,
        currency: None,
        to: None,
        not_before: before(noon(), HOUR),
        expires: after(noon(), HOUR),
    };
    entry.signatures = vec![signed(2, &content, PORTAL)];
    assert!(Taking::new(when, HOUR).take(&mut list, &entry).is_some());
    assert!(!list.has(&written, RIGHTS, when));
}

// Verifies: GRD-018, GRD-019, GRD-030.
#[tokio::test]
async fn the_functions_of_the_registers_refuse_what_nobody_of_staff_has_signed() {
    let world = World::new(1_000_000).await;
    let role = world.db.as_module().await;
    for sql in [
        "SELECT guard.put_policy(2, 'x', sha256('x'), 0, false, 'a', 'b')",
        "SELECT guard.put_stop(1, 'x', 'cell', 'lift', NULL, NULL)",
        "SELECT guard.lift_stop(1, 'x', 'cell', NULL, 'a', 'b')",
        "SELECT guard.put_release('release-two', '{en}', false, 'a', 'b')",
        "SELECT guard.put_release('release-one', '{en}', true, 'a', 'a')",
        "SELECT guard.put_cover('lac', 'pty', 'ETB', 1, 9, 1000)",
        "INSERT INTO guard.policy_signature VALUES (1, 'a')",
        "INSERT INTO guard.watch VALUES (true, 1, 1)",
        "UPDATE guard.cover SET available = available + 1",
    ] {
        assert!(role.batch_execute(sql).await.is_err(), "{sql}");
    }
}

/// A permit under a hold, copied from the first one for another movement.
fn held(n: u8) -> String {
    format!(
        "INSERT INTO guard.permit SELECT (jsonb_populate_record(NULL::guard.permit, \
         to_jsonb(p) || '{{\"id\": \"prm_{n}\", \"instruction_hash\": \"\\\\x{}\", \
         \"instruction_id\": \"i{n}\", \"request_key\": \"k{n}\", \"statement\": null, \
         \"permit_hash\": null, \"part\": \"other#{n}\", \"movement\": \"other\", \
         \"held\": 60000}}')).* FROM guard.permit p WHERE p.n = 1",
        format!("{n:02}").repeat(32)
    )
}

// Verifies: GRD-020, GRD-026.
#[tokio::test]
async fn the_database_holds_all_parts_of_a_movement_within_one_hold() {
    let world = World::new(1_000_000).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    let mut role = world.db.as_module().await;
    let attempt = role.transaction().await.unwrap();
    attempt.batch_execute(&held(1)).await.unwrap();
    assert!(attempt.batch_execute(&held(2)).await.is_err());
}

// Verifies: GRD-001.
// Example: GRD-001/a
#[tokio::test]
async fn no_operation_waits_without_an_end() {
    let world = World::new(1_000_000).await;
    let slow = world.db.as_owner_again().await;
    let hold = "BEGIN; SELECT * FROM guard.head FOR UPDATE";
    slow.batch_execute(hold).await.unwrap();
    let parties = world.cell.home.identity_part.clone();
    let guard = world.guard();
    let answer = guard.end_key(&parties, Hash::of(b"key")).await;
    assert_eq!(answer, Err(GuardUnavailable));
}

// Verifies: GRD-002.
#[tokio::test]
async fn a_stopped_part_adds_nothing_to_a_register() {
    let mut world = World::new(1_000_000).await;
    let watch = Peer::second_key("watch", 10);
    let keys = [
        world.cell.watch.key::<proofs::Cover>(),
        watch.key::<proofs::Stop>(),
    ];
    world.cell.home.watch.keys = proofs::Keys::new(keys.into()).unwrap();
    let order = proofs::Stop {
        n: 1,
        action: proofs::StopAction::Restrict(proofs::Restrict {
            restriction: Restriction::Stop,
            scope: Scope::Part(text("staff")),
            level: None,
        }),
        reason: text("signal"),
        until: None,
    };
    let named: proofs::StopId = id("stp", 1);
    let common = watch.common(&named.write(), noon(), after(noon(), MINUTE));
    let statement = watch.sign(&common, &order);
    let guard = world.guard();
    guard.put_stop(&world.watch(), &statement).await.unwrap();
    let content = StaffContent {
        kind: StaffKind::Policy,
        op: text("guard.SignPolicy"),
        reference: text("guard_policy_2"),
        digest: Hash::of(b"policy"),
        effect: proofs::Effect::Tightens,
        amount: None,
        currency: None,
        to: None,
        not_before: before(noon(), HOUR),
        expires: after(noon(), HOUR),
    };
    let written = policy_content().complete().unwrap();
    let staff = world.cell.home.staff_part.clone();
    let signature = signed(1, &content, PORTAL);
    let answer = guard.propose_policy(&staff, &written, &signature).await;
    assert_eq!(answer, Err(Stopped));
}
