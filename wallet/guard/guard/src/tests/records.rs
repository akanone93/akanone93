// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Records, alarms and notices.

use core::fmt::Write as _;

use proofs::Word as _;

use super::bench::TO;
use super::database::Db;
use super::standing::account;
use super::stored::World;
use crate::refusal::GuardError::{AlreadyUsed, EvidenceInvalid, InstructionInvalid};
use crate::time::{DAY, HOUR};

async fn alarms(world: &World) -> Vec<(String, String)> {
    let found = world.guard().alarms(&world.watch(), 0, 100).await.unwrap();
    found
        .into_iter()
        .map(|one| (one.part, one.reason))
        .collect()
}

fn named(part: &str, reason: &str) -> (String, String) {
    (part.to_owned(), reason.to_owned())
}

// Verifies: GRD-060, GRD-061.
#[tokio::test]
async fn a_sign_of_a_break_in_raises_the_alarm_that_names_the_part() {
    let world = World::new(1_000_000).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    assert_eq!(alarms(&world).await, []);
    let again = world.request(2, 1);
    for _ in 0..2 {
        assert_eq!(world.ask(&again).await, Err(AlreadyUsed));
    }
    // The stored answer is one record and one alarm, however often it is asked for.
    assert_eq!(alarms(&world).await, [named("engine", "ALREADY_USED")]);
    let records = world.guard().records(&world.watch(), 0, 10).await.unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[1].result, "ALREADY_USED");

    // What leaves no record leaves an alarm all the same.
    let mut unsigned = world.request(3, 3);
    unsigned.instruction = "invented".to_owned();
    assert_eq!(world.ask(&unsigned).await, Err(InstructionInvalid));
    let watch = world.watch();
    let other = world.guard().request_permit(&watch, &unsigned).await;
    assert_eq!(other.unwrap_err(), EvidenceInvalid);
    let thumbprint = world.phone.device.thumbprint();
    let ended = world.guard().end_key(&watch, thumbprint).await;
    assert_eq!(ended, Err(EvidenceInvalid));
    let found = alarms(&world).await;
    let expected = [
        named("engine", "INSTRUCTION_INVALID"),
        named("watch", "EVIDENCE_INVALID"),
        named("watch", "EVIDENCE_INVALID"),
    ];
    assert_eq!(found[1..], expected);
    let engine = world.guard().alarms(&world.engine(), 0, 100).await;
    assert_eq!(engine, Err(EvidenceInvalid));

    // The module can neither take an alarm away nor write one past the function.
    let module = world.db.as_module().await;
    for sql in [
        "DELETE FROM guard.alarm",
        "UPDATE guard.alarm SET part = 'x'",
        "INSERT INTO guard.alarm (part, reason, at) VALUES ('x', 'y', 0)",
        "DELETE FROM guard.notice",
    ] {
        assert!(module.execute(sql, &[]).await.is_err(), "{sql}");
    }
}

// Verifies: GRD-013, GRD-062.
#[tokio::test]
async fn the_owner_of_a_destination_is_named_in_a_notice() {
    let mut world = World::new(1_000_000).await;
    world.founded().await;
    for n in [3, 4] {
        world.person(n).await;
        world.assign(n, &["wallet.guard.destination"], None).await;
    }
    world.advance(DAY + HOUR);
    let (guard, staff) = (world.guard(), world.staff_part());
    let good = account(&world, [3, 4]);
    let refused = account(&world, [3, 3]);
    let answer = guard.register_destination(&staff, &refused).await;
    assert_eq!(answer, Err(EvidenceInvalid));
    for _ in 0..2 {
        guard.register_destination(&staff, &good).await.unwrap();
    }
    guard
        .end_destination(&world.engine(), &good.id)
        .await
        .unwrap();
    let found = guard.notices(&world.watch(), 0, 10).await.unwrap();
    let states: Vec<&str> = found.iter().map(|one| one.state.as_str()).collect();
    assert_eq!(states, ["registered", "ended"]);
    let owner = Some(good.owner.write());
    assert!(found.iter().all(|one| one.owner == owner));
    let told = format!("{found:?}");
    assert!(!told.contains("251911223344"), "no account number");
}

/// Every row of every table of the guard, as text; bytes stand there in hexadecimal.
async fn everything(db: &Db) -> String {
    let tables = "SELECT tablename::text FROM pg_tables WHERE schemaname = 'guard'";
    let mut all = String::new();
    for table in db.owner.query(tables, &[]).await.unwrap() {
        let name: String = table.get(0);
        let query = format!("SELECT coalesce(string_agg(t::text, ' '), '') FROM guard.{name} t");
        let row = db.owner.query_one(&query, &[]).await.unwrap();
        all.push_str(&row.get::<_, String>(0));
    }
    all
}

fn hexadecimal(value: &str) -> String {
    value.bytes().fold(String::new(), |mut all, byte| {
        write!(all, "{byte:02x}").unwrap();
        all
    })
}

// Verifies: GRD-062.
#[tokio::test]
async fn no_account_number_stands_in_clear_or_as_a_plain_hash() {
    let mut world = World::new(1_000_000).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    world.founded().await;
    for n in [3, 4] {
        world.person(n).await;
        world.assign(n, &["wallet.guard.destination"], None).await;
    }
    world.advance(DAY + HOUR);
    let (guard, staff) = (world.guard(), world.staff_part());
    let grant = account(&world, [3, 4]);
    guard.register_destination(&staff, &grant).await.unwrap();
    let written = grant.to.write();
    let number = written.rsplit(['/', ':']).next().unwrap();
    let all = everything(&world.db).await;
    for clear in [number, TO.rsplit(['/', ':']).next().unwrap()] {
        assert!(!all.contains(clear), "a number in clear");
        assert!(
            !all.contains(&hexadecimal(clear)),
            "a number in clear bytes"
        );
    }
    let plain = "SELECT count(*) FROM guard.permit WHERE to_hash = sha256(convert_to($1, 'UTF8'))";
    let row = world.db.owner.query_one(plain, &[&TO]).await.unwrap();
    assert_eq!(row.get::<_, i64>(0), 0, "a hash without a key");
    let found = guard.notices(&world.watch(), 0, 10).await.unwrap();
    let last = written.get(written.len() - 4..).unwrap();
    assert_eq!(found[0].last_four.as_deref(), Some(last));

    // Written as the role of the module: a proof in clear is not taken.
    let module = world.db.as_module().await;
    for register in ["mandate", "destination"] {
        let note = "SELECT guard.note($1, 'x', convert_to('0000clear', 'UTF8'))";
        let refused = module.execute(note, &[&register]).await.unwrap_err();
        let constraint = refused.as_db_error().and_then(|error| error.constraint());
        assert_eq!(constraint, Some("sealed"), "{register}");
    }
}
