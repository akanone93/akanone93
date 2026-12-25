// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Replay by proof: only what has a genuine proof, once, after any stop, from an archive that
//! fits its roots, and written by the role of the program.

#![allow(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    clippy::format_collect,
    clippy::missing_panics_doc,
    clippy::unused_async_trait_impl,
    clippy::unused_self,
    clippy::needless_lifetimes,
    clippy::elidable_lifetime_names,
    clippy::await_holding_lock,
    reason = "tests may stop"
)]

#[allow(dead_code, reason = "not every test uses every part of the old cell")]
#[path = "support/cell.rs"]
mod cell;
mod support;

use std::sync::atomic::Ordering;

use cell::{
    A, B, Cell, DATABASE, HOUSE, Memory, Moved, Old, PAYEE, PHONE, Phone, World, confirmation,
    journal, keyring, movement_id, opening, proof, public, salary, stamp,
};
use proofs::{Amount, Connector, Hash, InboundSeen, Instant, Seen};
use support::{CELL, TestKey, database, folder, uuid, w};
use tokio_postgres::Client;
use wallet_recovery::ports::{Keyring, Received};
use wallet_recovery::replay::{LOCK, Rebuild, Summary};
use wallet_recovery::{Fault, MIGRATIONS};
use wallet_verify::{Archive, Fault as Unfit, Folder};

const NEW: &str = "cel_01jv0000000000000000000009";

async fn state() -> (String, Client) {
    let name = database(MIGRATIONS).await;
    let client = support::connect("wallet_recovery", &name).await;
    (name, client)
}

async fn replay<S: Archive>(
    archive: &S,
    last: u64,
    keys: &Keyring<cell::Persons>,
    (engine, outside): (&Cell, &World),
    state: &mut Client,
) -> Result<Summary, Fault> {
    let databases = [DATABASE.to_owned()];
    let public = public(CELL);
    let rebuild = Rebuild {
        archive,
        public: &public,
        last_root: last,
        databases: &databases,
        new_cell: NEW,
        engine,
        outside,
        keys,
        exits: &[],
        loss_accounts: &[],
        tracked: &[],
    };
    rebuild.replay(state).await
}

/// Money from outside, so that the payer can pay: movement `n` into account A's owner.
fn funded(old: &mut Old<impl Archive>, world: &World, n: u32, amount: u64, stated: Option<u64>) {
    let moved = Moved {
        n,
        kind: "bank_transfer_in",
        from: HOUSE,
        to: B,
        amount,
    };
    old.tx(&moved.rows());
    let to = confirmation(1, 1).1;
    let body = Connector {
        connector: w("bank-one"),
        external_ref: w(&format!("ref-{n}")),
        raw_hash: Hash::of(b"raw"),
        seen: Seen::Inbound(InboundSeen {
            amount: Amount::new(amount).unwrap(),
            currency: w("ETB"),
            to: w(&to),
            from_hash: Hash::of(b"from"),
            network_time: Instant::from_millis(1000).unwrap(),
        }),
    };
    let at = |ms| Instant::from_millis(ms).unwrap();
    let statement = stamp(CELL, "connector")
        .sign(
            &TestKey::new("connector", 3),
            &format!("seen-{n}"),
            (at(1000), at(60_000)),
            &body,
        )
        .unwrap();
    world
        .originals
        .lock()
        .unwrap()
        .insert(movement_id(n), statement);
    if let Some(amount) = stated {
        let received = Received {
            amount,
            currency: "ETB".into(),
            to,
        };
        let key = ("bank-one".to_owned(), format!("ref-{n}"));
        world.statements.lock().unwrap().insert(key, received);
    }
}

fn reason<'a>(summary: &'a Summary, n: u32) -> &'a str {
    let id = movement_id(n);
    let found = summary.open.iter().find(|(m, _)| *m == id);
    found.map_or("applied", |(_, why)| why)
}

/// Genuine payments 2 to 4 and every kind of false one.
fn attacked(old: &mut Old<impl Archive>, phone: &Phone) {
    for n in 2..=4 {
        old.tx(&phone.pays(n, 500 + u64::from(n)));
    }
    // 10: no proof. 11: the proof of movement 2. 12: a proof of another amount.
    // 13: a phone that is not the person's. 14: a type without a rule.
    old.tx(&Moved::p2p(10, 40_000).rows());
    let mut copied = Moved::p2p(11, 502).rows();
    copied.push(proof(11, &phone.sealed(&confirmation(502, 2).0)));
    old.tx(&copied);
    let mut other = Moved::p2p(12, 900).rows();
    other.push(proof(12, &phone.sealed(&confirmation(9, 12).0)));
    old.tx(&other);
    let mut stranger = Moved::p2p(13, 600).rows();
    stranger.push(proof(13, &Phone::new().sealed(&confirmation(600, 13).0)));
    old.tx(&stranger);
    let mut unknown = Moved::p2p(14, 600);
    unknown.kind = "float_topup";
    let mut unknown = unknown.rows();
    unknown.push(proof(14, &phone.sealed(&confirmation(600, 14).0)));
    old.tx(&unknown);
    // 15: a genuine confirmation booked to another account than the number that was seen.
    let mut diverted = Moved::p2p(15, 700);
    diverted.to = 4;
    let mut diverted = diverted.rows();
    diverted.push(proof(15, &phone.sealed(&confirmation(700, 15).0)));
    old.tx(&diverted);
    // 2 again: a second journal of a genuine movement, and a later change of its line.
    old.tx(&journal(300_002, 2, A, B, 502));
    let mut changed = journal(200_002, 2, A, B, 90_000);
    changed.remove(0);
    for row in &mut changed {
        row.1 = "update";
    }
    old.tx(&changed);
    let done = vec![("id", movement_id(2)), ("state", "completed".to_owned())];
    old.tx(&[("movement.movement", "update", done)]);
}

// Verifies: RCV-005.
// Example: RCV-005/a.
#[tokio::test]
async fn only_what_is_proven_is_applied_once_with_its_old_name() {
    let (phone, world, engine) = (Phone::new(), World::default(), Cell::default());
    let keys = keyring(&phone);
    let mut old = Old::new(Memory::default());
    salary(&mut old, &world);
    attacked(&mut old, &phone);
    let last = old.seal(CELL);
    // What came after the last root is read too, as far as the chain goes.
    old.tx(&phone.pays(5, 505));
    let (_, mut client) = state().await;
    let ports = (&engine, &world);
    let summary = replay(&old.archive, last, &keys, ports, &mut client)
        .await
        .unwrap();
    assert_eq!(summary.applied, 5, "{:?}", summary.open);
    let why: Vec<_> = (10..=15).map(|n| reason(&summary, n)).collect();
    assert_eq!(
        why,
        [
            "no_proof",
            "proof_used",
            "false",
            "false",
            "no_rule",
            "false"
        ]
    );
    let paid = 502 + 503 + 504 + 505;
    assert_eq!((engine.money(A), engine.money(B)), (100_000 - paid, paid));
    let held = engine.held.lock().unwrap();
    let second = &held[&format!("movement/{}", movement_id(2))];
    assert_eq!(second.reference, "REF2");
    assert_eq!(second.state, "completed");
    assert_eq!(second.journal, uuid(200_002));
    assert_eq!(second.created_ms, 1_002);
    assert_eq!(second.lines[0].amount, 502);
    drop(held);
    let again = replay(&old.archive, last, &keys, ports, &mut client).await;
    assert_eq!(again.unwrap(), summary);
}

// Verifies: RCV-005.
#[tokio::test]
async fn money_from_outside_needs_the_original_message_and_the_statement() {
    let (phone, world, engine) = (Phone::new(), World::default(), Cell::default());
    let keys = keyring(&phone);
    let mut old = Old::new(Memory::default());
    old.tx(&opening());
    funded(&mut old, &world, 1, 900, Some(900));
    funded(&mut old, &world, 2, 800, None);
    funded(&mut old, &world, 3, 700, Some(70));
    // Booked without a message, and booked with another amount than the message says.
    old.tx(&Moved {
        n: 4,
        kind: "bank_transfer_in",
        from: HOUSE,
        to: B,
        amount: 5_000,
    }
    .rows());
    funded(&mut old, &world, 5, 10, Some(10));
    let statement = world.originals.lock().unwrap()[&movement_id(5)].clone();
    old.tx(&Moved {
        n: 6,
        kind: "bank_transfer_in",
        from: HOUSE,
        to: B,
        amount: 10,
    }
    .rows());
    world
        .originals
        .lock()
        .unwrap()
        .insert(movement_id(6), statement);
    let last = old.seal(CELL);
    let (_, mut client) = state().await;
    let ports = (&engine, &world);
    let summary = replay(&old.archive, last, &keys, ports, &mut client)
        .await
        .unwrap();
    let why: Vec<_> = (1..=6).map(|n| reason(&summary, n)).collect();
    let expected = [
        "applied",
        "not_stated_yet",
        "statement_differs",
        "no_original",
        "applied",
        "proof_used",
    ];
    assert_eq!(why, expected);
    // The statement arrives: what waited is applied by the next run.
    let received = Received {
        amount: 800,
        currency: "ETB".into(),
        to: confirmation(1, 1).1,
    };
    let key = ("bank-one".to_owned(), "ref-2".to_owned());
    world.statements.lock().unwrap().insert(key, received);
    let summary = replay(&old.archive, last, &keys, ports, &mut client)
        .await
        .unwrap();
    assert_eq!(reason(&summary, 2), "applied");
    assert_eq!(engine.money(B), 900 + 800 + 10);
}

// Verifies: RCV-005, RCV-007.
#[tokio::test]
async fn a_run_stopped_at_every_step_ends_the_same() {
    let (phone, world) = (Phone::new(), World::default());
    let keys = keyring(&phone);
    let mut old = Old::new(Memory::default());
    salary(&mut old, &world);
    attacked(&mut old, &phone);
    // More than one batch.
    for n in 100..700 {
        old.tx(&phone.pays(n, 1));
    }
    let last = old.seal(CELL);
    let mut whole = None;
    let mut stops = 0;
    // 0 never stops; each further number stops before or after one call of the engine.
    for stop in 0.. {
        let (engine, (_, mut client)) = (Cell::default(), state().await);
        engine.stop_at.store(stop, Ordering::SeqCst);
        let ports = (&engine, &world);
        let first = replay(&old.archive, last, &keys, ports, &mut client).await;
        let done = match first {
            Ok(done) => done,
            Err(fault) => {
                assert_eq!(fault, Fault::Port, "{stop}");
                stops += 1;
                engine.stop_at.store(0, Ordering::SeqCst);
                replay(&old.archive, last, &keys, ports, &mut client)
                    .await
                    .unwrap()
            }
        };
        let money = (engine.money(A), engine.money(B));
        let end = (done, engine.held.lock().unwrap().len(), money);
        match &whole {
            None => {
                assert_eq!(end.1, 604);
                whole = Some(end);
            }
            Some(whole) => assert!(*whole == end, "{stop}"),
        }
        if stop > 0 && stops < stop {
            break;
        }
    }
    assert_eq!(
        stops, 8,
        "open, two batches and the values, before and after"
    );
}

// Verifies: RCV-005.
#[tokio::test]
async fn two_runs_at_once_and_an_engine_of_another_run_are_refused() {
    let (phone, world, engine) = (Phone::new(), World::default(), Cell::default());
    let keys = keyring(&phone);
    let mut old = Old::new(Memory::default());
    salary(&mut old, &world);
    old.tx(&phone.pays(2, 5));
    let last = old.seal(CELL);
    let (name, mut client) = state().await;
    let other = support::connect("wallet_recovery", &name).await;
    let ports = (&engine, &world);
    other
        .execute("SELECT pg_advisory_lock($1)", &[&LOCK])
        .await
        .unwrap();
    let busy = replay(&old.archive, last, &keys, ports, &mut client).await;
    assert_eq!(busy, Err(Fault::Busy));
    assert!(engine.held.lock().unwrap().is_empty());
    other
        .execute("SELECT pg_advisory_unlock($1)", &[&LOCK])
        .await
        .unwrap();
    replay(&old.archive, last, &keys, ports, &mut client)
        .await
        .unwrap();
    // A fresh state beside an engine that is not empty.
    let (_, mut fresh) = state().await;
    let refused = replay(&old.archive, last, &keys, ports, &mut fresh).await;
    assert_eq!(refused, Err(Fault::Differs));
}

fn history<S: Archive>(archive: S, phone: &Phone, world: &World) -> Old<S> {
    let mut old = Old::new(archive);
    salary(&mut old, world);
    old.seal(CELL);
    old.tx(&phone.pays(2, 5));
    old.seal(CELL);
    old.tx(&phone.pays(3, 6));
    old.seal(CELL);
    old
}

async fn refused(archive: &Folder, last: u64, world: &World, phone: &Phone) -> Fault {
    let (engine, (_, mut client)) = (Cell::default(), state().await);
    let keys = keyring(phone);
    let result = replay(archive, last, &keys, (&engine, world), &mut client).await;
    assert!(
        engine.accounts.lock().unwrap().is_empty(),
        "nothing was done"
    );
    result.unwrap_err()
}

// Verifies: RCV-004, RCV-005.
#[tokio::test]
async fn an_archive_that_was_touched_gives_nothing() {
    let (phone, world) = (Phone::new(), World::default());
    let built = |name: &str| {
        let path = folder(name);
        history(Folder(path.clone()), &phone, &world);
        path
    };
    let file = |path: &std::path::Path, n: u64| path.join(DATABASE).join(n.to_string());
    let missing = built("missing");
    std::fs::remove_file(file(&missing, 4)).unwrap();
    let doubled = built("doubled");
    std::fs::copy(file(&doubled, 3), file(&doubled, 4)).unwrap();
    let reordered = built("reordered");
    let (first, second) = (file(&reordered, 3), file(&reordered, 4));
    let held = std::fs::read(&first).unwrap();
    std::fs::copy(&second, &first).unwrap();
    std::fs::write(&second, held).unwrap();
    let changed = built("changed");
    let bytes = std::fs::read(file(&changed, 2)).unwrap();
    let text = String::from_utf8(bytes).unwrap().replace("ETB", "USD");
    std::fs::write(file(&changed, 2), text).unwrap();
    for (path, fault) in [
        (missing, Unfit::Missing),
        (doubled, Unfit::Twice),
        (reordered, Unfit::Missing),
        (changed, Unfit::Broken),
    ] {
        let got = refused(&Folder(path), 3, &world, &phone).await;
        assert_eq!(got, Fault::Archive(fault));
    }
    // An older copy: the second place names a root that it does not have.
    let older = built("older");
    std::fs::remove_file(older.join("roots").join("3")).unwrap();
    let got = refused(&Folder(older), 3, &world, &phone).await;
    assert_eq!(got, Fault::Archive(Unfit::Missing));
    // The roots of another cell.
    let foreign = folder("foreign");
    let mut old = Old::new(Folder(foreign.clone()));
    old.tx(&opening());
    old.seal("cel_01jv0000000000000000000007");
    let got = refused(&Folder(foreign), 1, &world, &phone).await;
    assert_eq!(got, Fault::Archive(Unfit::Signature));
}

// Verifies: RCV-005, RCV-007.
#[tokio::test]
async fn a_begun_run_takes_no_older_root_and_no_other_chain() {
    let (phone, world, engine) = (Phone::new(), World::default(), Cell::default());
    let keys = keyring(&phone);
    let old = history(Memory::default(), &phone, &world);
    let (_, mut client) = state().await;
    let ports = (&engine, &world);
    replay(&old.archive, 2, &keys, ports, &mut client)
        .await
        .unwrap();
    // A newer root of the same chain goes on.
    let done = replay(&old.archive, 3, &keys, ports, &mut client).await;
    assert_eq!(done.unwrap().applied, 3);
    let older = replay(&old.archive, 1, &keys, ports, &mut client).await;
    assert_eq!(older, Err(Fault::Differs));
    let other = history(Memory::default(), &Phone::new(), &world);
    let another = replay(&other.archive, 3, &keys, ports, &mut client).await;
    assert_eq!(another, Err(Fault::Differs));
}

// Verifies: RCV-005.
#[tokio::test]
async fn the_database_keeps_one_proof_for_one_movement_and_no_decision_is_taken_back() {
    let (_, client) = state().await;
    let (one, two) = (uuid(1), uuid(2));
    let ok = [
        format!("INSERT INTO recovery.used_proof VALUES ('confirmation/x', '{one}')"),
        format!("INSERT INTO recovery.movement VALUES ('{one}', '{one}', 'apply', '', true)"),
        format!("INSERT INTO recovery.movement VALUES ('{two}', NULL, 'left', 'false', false)"),
    ];
    for sql in ok {
        client.execute(&sql, &[]).await.unwrap();
    }
    for sql in [
        // The same proof for another, a second proof for one, a movement without a proof.
        format!("INSERT INTO recovery.used_proof VALUES ('confirmation/x', '{two}')"),
        format!("INSERT INTO recovery.used_proof VALUES ('confirmation/y', '{one}')"),
        format!(
            "UPDATE recovery.movement SET decision = 'apply', journal = '{two}' WHERE id = '{two}'"
        ),
        format!("UPDATE recovery.movement SET applied = false WHERE id = '{one}'"),
        format!("UPDATE recovery.movement SET applied = true WHERE id = '{two}'"),
        format!("UPDATE recovery.movement SET journal = '{two}' WHERE id = '{one}'"),
        "UPDATE recovery.used_proof SET movement = movement".to_owned(),
        "DELETE FROM recovery.movement".to_owned(),
        "DELETE FROM recovery.used_proof".to_owned(),
        "UPDATE recovery.run SET root = 1".to_owned(),
    ] {
        assert!(client.execute(&sql, &[]).await.is_err(), "{sql}");
    }
    let run = |cell: &str| {
        format!(
            "INSERT INTO recovery.run (cell, new_cell, root, root_hash) VALUES ('a', '{cell}', 1, decode(repeat('00', 32), 'hex'))"
        )
    };
    assert!(
        client.execute(&run("a"), &[]).await.is_err(),
        "the old cell"
    );
    client.execute(&run("b"), &[]).await.unwrap();
    assert!(
        client.execute(&run("c"), &[]).await.is_err(),
        "a second run"
    );
    assert_eq!((PAYEE.len(), PHONE.len()), (30, 19));
}
