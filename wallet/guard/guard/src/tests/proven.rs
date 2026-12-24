// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks on the registers: rows that are forged, altered, removed and exchanged, by the role of
//! the program and by the owner of the database.

use proofs::Word as _;

use super::bench::{Peer, Phone, id, noon, party};
use super::stored::World;
use crate::refusal::GuardError::{self, Unproven};
use crate::time::{HOUR, after};

/// The alarm that a payment meets: its register and row.
async fn alarm(world: &World) -> (&'static str, String) {
    match world.ask(&world.request(1, 1)).await {
        Err(error @ Unproven { register, row }) => {
            assert!(error.is_alarm());
            (register, row.as_str().to_owned())
        }
        other => panic!("{other:?}"),
    }
}

// Verifies: GRD-010, GRD-016.
#[tokio::test]
async fn the_role_writes_no_register_by_itself() {
    let world = World::new(1_000_000).await;
    let module = world.db.as_module().await;
    for table in [
        "approval_key",
        "ended_key",
        "quiet",
        "staff_ceremony",
        "staff_credential",
        "staff_assigned",
        "staff_gone",
        "staff_withdrawn",
        "staff_content",
        "policy",
        "policy_proposal",
        "policy_signature",
        "policy_objection",
        "stop",
        "release",
        "journal",
        "seal",
    ] {
        for sql in [
            format!("INSERT INTO guard.{table} DEFAULT VALUES"),
            format!("DELETE FROM guard.{table}"),
        ] {
            let fault = module.batch_execute(&sql).await.unwrap_err();
            let denied = fault.code().map(tokio_postgres::error::SqlState::code);
            assert_eq!(denied, Some("42501"), "{sql}");
        }
    }
}

// Verifies: GRD-010, GRD-016, GRD-019.
#[tokio::test]
async fn a_row_that_the_owner_forges_is_never_used() {
    let digest = "decode(repeat('00', 32), 'hex')";
    let forged = [
        (
            "staff_credential",
            "stf-x",
            format!(
                "INSERT INTO guard.staff_credential (credential, staff, public_key, first_day, \
                 last_day, acts_from, by_ceremony) VALUES ({digest}, 'stf-x', \
                 decode(repeat('04', 65), 'hex'), '2026-01-01', '2027-01-01', 0, true)"
            ),
        ),
        (
            "staff_assigned",
            "stf-x",
            "INSERT INTO guard.staff_assigned (staff, kind, name, first_day, last_day, \
             acts_from) VALUES ('stf-x', 'permission', 'wallet.config.approve', \
             '2026-01-01', '2027-01-01', 0)"
                .to_owned(),
        ),
        (
            "release",
            "evil",
            "INSERT INTO guard.release (digest, languages) VALUES ('evil', '{en}')".to_owned(),
        ),
        (
            "policy",
            "2",
            "INSERT INTO guard.policy (version, content, digest, effective_at) \
             SELECT 2, content, digest, 0 FROM guard.policy"
                .to_owned(),
        ),
        (
            "stop",
            "1",
            "INSERT INTO guard.stop (n, statement, scope, restriction) \
             VALUES (1, 'x', 'cell', 'lift')"
                .to_owned(),
        ),
    ];
    for (register, row, sql) in forged {
        let world = World::new(1_000_000).await;
        world.db.run(&sql).await;
        assert_eq!(alarm(&world).await, (register, row.to_owned()), "{sql}");
        assert_eq!(world.granted().await, 0);
    }
}

// Verifies: GRD-010, GRD-014.
#[tokio::test]
async fn an_altered_removed_or_exchanged_row_is_never_used() {
    let phone = Phone::new(1).approval.thumbprint().write();
    let other = Phone::new(2).approval;
    let public = other.public.iter().map(|byte| format!("{byte:02x}"));
    let public: String = public.collect();
    for sql in [
        format!(
            "UPDATE guard.approval_key SET party_id = '{}' WHERE kind = 'approval'",
            party(2).write()
        ),
        format!(
            "UPDATE guard.approval_key SET public_key = decode('{public}', 'hex') \
             WHERE kind = 'approval'"
        ),
        "UPDATE guard.approval_key SET added_at = 1 WHERE kind = 'approval'".to_owned(),
        "ALTER TABLE guard.approval_key DISABLE TRIGGER ALL; \
         DELETE FROM guard.approval_key WHERE kind = 'approval'"
            .to_owned(),
    ] {
        let world = World::new(1_000_000).await;
        world.db.run(&sql).await;
        let (register, row) = alarm(&world).await;
        assert!(register == "approval_key" || register == "quiet", "{sql}");
        let known = [phone.clone(), party(1).write(), party(2).write()];
        assert!(known.contains(&row), "{sql}: {row}");
    }
    for sql in [
        "UPDATE guard.release SET languages = '{de}'",
        "UPDATE guard.policy SET effective_at = 1",
    ] {
        let world = World::new(1_000_000).await;
        let off = "SET session_replication_role = replica; ";
        world.db.run(&format!("{off}{sql}")).await;
        assert!(matches!(
            world.ask(&world.request(1, 1)).await,
            Err(Unproven { .. })
        ));
    }
}

// Verifies: GRD-014.
#[tokio::test]
async fn the_end_of_a_key_cannot_be_taken_out_again() {
    let world = World::new(1_000_000).await;
    let identity = world.cell.home.identity_part.clone();
    let key = world.phone.approval.thumbprint();
    world.guard().end_key(&identity, key).await.unwrap();
    world
        .db
        .run(
            "SET session_replication_role = replica; DELETE FROM guard.ended_key; \
             UPDATE guard.approval_key SET ended = false",
        )
        .await;
    let (register, row) = alarm(&world).await;
    assert_eq!((register, row), ("approval_key", key.write()));
}

// Verifies: GRD-010, GRD-016.
#[tokio::test]
async fn an_entry_that_is_altered_removed_or_exchanged_stops_the_guard() {
    let alterations = [
        "UPDATE guard.journal SET name = 'x' WHERE n = 2",
        "DELETE FROM guard.journal WHERE n = 2",
        "UPDATE guard.journal SET n = 90 WHERE n = 1; \
         UPDATE guard.journal SET n = 1 WHERE n = 2; \
         UPDATE guard.journal SET n = 2 WHERE n = 90",
    ];
    for sql in alterations {
        let world = World::new(1_000_000).await;
        let off = "SET session_replication_role = replica; ";
        world.db.run(&format!("{off}{sql}")).await;
        let started = world.guard().check_registers().await;
        assert!(
            matches!(
                started,
                Err(Unproven {
                    register: "journal",
                    ..
                })
            ),
            "{sql}: {started:?}"
        );
    }
}

// Verifies: GRD-010.
#[tokio::test]
async fn an_instance_does_not_go_on_with_a_shorter_chain() {
    let world = World::new(1_000_000).await;
    let guard = world.guard();
    guard.check_registers().await.unwrap();
    world
        .db
        .run(
            "SET session_replication_role = replica; \
             DELETE FROM guard.journal WHERE register = 'fixture_policy'; \
             DELETE FROM guard.policy",
        )
        .await;
    for _ in 0..2 {
        let answer = guard.check_registers().await;
        assert!(matches!(answer, Err(Unproven { .. })), "{answer:?}");
    }
}

// Verifies: GRD-015, GRD-018.
#[tokio::test]
async fn an_entry_that_adds_power_needs_the_seal_and_its_proof() {
    for register in [
        "stop",
        "lift",
        "release",
        "policy",
        "staff_entry",
        "journal",
    ] {
        let world = World::new(1_000_000).await;
        let module = world.db.as_module().await;
        let proof = crate::store::journal::Pack::default()
            .at(noon())
            .number(0)
            .text(&id::<proofs::StopId>("stp", 1).write())
            .at(after(noon(), HOUR));
        let note = "SELECT guard.note($1, '1', $2)";
        module.execute(note, &[&register, &proof.0]).await.unwrap();
        let answer: Result<(), GuardError> = world.guard().check_registers().await;
        assert!(
            matches!(answer, Err(Unproven { .. })),
            "{register}: {answer:?}"
        );
    }
}

// Verifies: GRD-010.
#[tokio::test]
async fn a_hundred_thousand_keys_are_proven_within_seconds() {
    let world = World::new(1_000_000).await;
    world
        .db
        .run(
            "SET session_replication_role = replica; \
             DO $$ BEGIN FOR i IN 1..100000 LOOP \
             PERFORM guard.note('approval_key', 'k' || i || ' p' || i || ' 0', \
             decode(repeat('ab', 2000), 'hex')); END LOOP; END $$",
        )
        .await;
    let row = "SELECT n, hash FROM guard.journal ORDER BY n DESC LIMIT 1";
    let row = world.db.owner.query_one(row, &[]).await.unwrap();
    let (n, hash): (i64, Vec<u8>) = (row.get(0), row.get(1));
    let bytes = [
        b"wallet-guard-register\0".as_slice(),
        &n.to_be_bytes(),
        &hash,
    ]
    .concat();
    let signature = Peer::new("guard", 9).sign_bytes(&bytes);
    let seal = "SELECT guard.put_seal($1, $2)";
    world
        .db
        .owner
        .execute(seal, &[&n, &signature])
        .await
        .unwrap();
    let guard = world.guard();
    let started = std::time::Instant::now();
    guard.check_registers().await.unwrap();
    let started = std::time::Instant::now();
    guard.check_registers().await.unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}
