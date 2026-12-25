// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money that left without a proof, and values of persons that were changed without one.

#![allow(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl,
    clippy::unused_self,
    clippy::format_collect,
    clippy::format_push_string,
    reason = "tests may stop"
)]

#[allow(dead_code, reason = "only a part of the books is used here")]
#[path = "support/books.rs"]
mod books;
#[allow(dead_code, reason = "only a part of the old cell is used here")]
#[path = "support/cell.rs"]
mod cell;
#[allow(dead_code, reason = "only a part of the new cell is used here")]
#[path = "support/newcell.rs"]
mod newcell;
#[allow(dead_code, reason = "only a part is used here")]
mod support;

use std::sync::atomic::Ordering;

use books::{Judged, books};
use cell::{
    A, B, DATABASE, HOUSE, Memory, Moved, MovementType, Old, PAYEE, PAYER, Phone, Row,
    confirmation_of, hex, keyring, movement_id, public, salary, stamp,
};
use newcell::{Cell, World};
use proofs::{Hash, Instant, PinChannel, PinProof, PinPurpose, PinWay};
use support::{CELL, TestKey, connect, database, uuid, w};
use tokio_postgres::Client;
use wallet_recovery::changes::{Attribute, Profile, Tracked, change_hash};
use wallet_recovery::compare::{compare, open_cell};
use wallet_recovery::exits::compare_exit;
use wallet_recovery::ports::Departure;
use wallet_recovery::replay::{Rebuild, Summary};
use wallet_recovery::{Fault, MIGRATIONS};

const LOSS: u32 = 5_400;
/// ETB 90,000.00 in minor units.
const STOLEN: u64 = 9_000_000;

async fn replay(
    old: &Old<Memory>,
    last: u64,
    phone: &Phone,
    (engine, world): (&Cell, &World),
    state: &mut Client,
    (accounts, tracked): (&[(String, String)], &[Tracked]),
) -> Result<Summary, Fault> {
    let (keys, public, databases) = (keyring(phone), public(CELL), [DATABASE.to_owned()]);
    let exits = ["bank".to_owned()];
    let rebuild = Rebuild {
        archive: &old.archive,
        public: &public,
        last_root: last,
        databases: &databases,
        new_cell: "cel_01jv0000000000000000000009",
        engine,
        outside: world,
        keys: &keys,
        exits: &exits,
        loss_accounts: accounts,
        tracked,
    };
    rebuild.replay(state).await
}

async fn state() -> (String, Client) {
    let name = database(MIGRATIONS).await;
    let client = connect("wallet_recovery", &name).await;
    (name, client)
}

fn loss_accounts() -> Vec<(String, String)> {
    vec![("ETB".into(), uuid(LOSS))]
}

fn gone(reference: &str, movement: Option<u32>, amount: u64, to: &str) -> Departure {
    Departure {
        reference: reference.into(),
        movement: movement.map(movement_id),
        amount,
        currency: "ETB".into(),
        to: to.into(),
        clearing: uuid(HOUSE),
    }
}

/// The salary of 100,000 (1); a genuine payment to a bank of 900 (2); 90,000 sent out without a
/// confirmation (3); and what the bank says has left.
fn stolen(phone: &Phone, world: &World) -> (Old<Memory>, u64) {
    let mut old = Old::new(Memory::default());
    salary(&mut old, world);
    old.tx(&phone.sends_out(2, 900));
    let mut out = Moved::p2p(3, 9_000);
    (out.kind, out.to) = ("bank_transfer_out", HOUSE);
    old.tx(&out.rows());
    let last = old.seal(CELL);
    let to = confirmation_of(1, 2, MovementType::BankTransferOut).1;
    let all = vec![
        // The genuine one, with more than was confirmed.
        gone("b-1", Some(2), 1_000, &to),
        gone("b-2", Some(3), STOLEN, &to),
        // Again for the genuine movement, and to another receiver under its name.
        gone("b-3", Some(2), 900, &to),
        gone("b-4", None, 5, "somewhere"),
    ];
    world.left.lock().unwrap().insert("bank".into(), all);
    (old, last)
}

const LOST: u64 = 100 + STOLEN + 900 + 5;

// Verifies: RCV-008.
// Example: RCV-008/a.
#[tokio::test]
async fn what_left_without_a_proof_is_a_loss_of_the_institution_once() {
    let (phone, world) = (Phone::new(), World::default());
    let (old, last) = stolen(&phone, &world);
    let accounts = loss_accounts();
    let mut stops = 0;
    // The run is stopped before and after each call of the engine, and then goes on.
    for stop in 0.. {
        let (engine, (name, mut client)) = (Cell::default(), state().await);
        engine.stop_at.store(stop, Ordering::SeqCst);
        let ports = (&engine, &world);
        let with = (accounts.as_slice(), [].as_slice());
        let first = replay(&old, last, &phone, ports, &mut client, with).await;
        let done = match first {
            Ok(done) => done,
            Err(fault) => {
                assert_eq!(fault, Fault::Port, "{stop}");
                stops += 1;
                engine.stop_at.store(0, Ordering::SeqCst);
                replay(&old, last, &phone, ports, &mut client, with)
                    .await
                    .unwrap()
            }
        };
        assert_eq!((done.applied, done.losses), (2, 4), "{stop}");
        let lost_sum = i64::try_from(LOST).unwrap();
        assert_eq!(engine.money(LOSS), -lost_sum, "{stop}");
        assert_eq!((engine.money(A), engine.money(B)), (100_000 - 900, 0));
        assert_eq!(engine.money(HOUSE), -100_000 + 900 + lost_sum);
        engine.stop_at.store(0, Ordering::SeqCst);
        let again = replay(&old, last, &phone, ports, &mut client, with).await;
        assert_eq!(again.unwrap(), done);
        if stop == 0 {
            explained(&engine, &world, &mut client, &name).await;
        }
        if stop > 0 && stops < stop {
            break;
        }
    }
    assert_eq!(stops, 8, "open, movements, losses and values");
}

/// The exit shows each thing as explained, and the books with the losses agree.
async fn explained(engine: &Cell, world: &World, client: &mut Client, name: &str) {
    let seen = compare_exit(client, world, "bank").await;
    assert_eq!(seen.err(), Some(Fault::Database), "the exit is not entered");
    let admin = connect("postgres", name).await;
    admin
        .execute("INSERT INTO recovery.exit VALUES ('bank')", &[])
        .await
        .unwrap();
    let seen = compare_exit(client, world, "bank").await.unwrap();
    assert!(seen.unexplained.is_empty(), "{:?}", seen.lines);
    let judged: [Judged; 3] = [
        (1, HOUSE, A, 100_000, "proven"),
        (2, A, HOUSE, 900, "proven"),
        (3, A, HOUSE, 9_000, "false"),
    ];
    let mut watch = connect("wallet_recovery", &books(&judged).await).await;
    let found = compare(&mut watch, client, engine).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    open_cell(client).await.unwrap();
}

// Verifies: RCV-005.
#[tokio::test]
async fn nothing_is_replayed_into_an_open_cell() {
    let (phone, world, engine) = (Phone::new(), World::default(), Cell::default());
    let mut old = Old::new(Memory::default());
    salary(&mut old, &world);
    let last = old.seal(CELL);
    let (_, mut client) = state().await;
    let (ports, with) = ((&engine, &world), (&[][..], &[][..]));
    replay(&old, last, &phone, ports, &mut client, with)
        .await
        .unwrap();
    let judged: [Judged; 1] = [(1, HOUSE, A, 100_000, "proven")];
    let mut watch = connect("wallet_recovery", &books(&judged).await).await;
    compare(&mut watch, &mut client, &engine).await.unwrap();
    open_cell(&client).await.unwrap();
    let again = replay(&old, last, &phone, ports, &mut client, with).await;
    assert_eq!(again, Err(Fault::Closed));
}

// Verifies: RCV-008.
#[tokio::test]
async fn a_movement_that_cannot_be_judged_is_not_booked_and_a_claim_names_its_movement() {
    let (phone, world, engine) = (Phone::new(), World::default(), Cell::default());
    let mut old = Old::new(Memory::default());
    salary(&mut old, &world);
    old.tx(&phone.sends_out(2, 900));
    old.tx(&phone.sends_out(3, 900));
    let mut unknown = Moved::p2p(4, 70);
    (unknown.kind, unknown.to) = ("float_withdrawal", HOUSE);
    old.tx(&unknown.rows());
    let last = old.seal(CELL);
    let to = confirmation_of(1, 2, MovementType::BankTransferOut).1;
    let states = |all| world.left.lock().unwrap().insert("bank".into(), all);
    states(vec![
        gone("b-1", Some(2), 900, &to),
        gone("b-2", Some(4), 70, &to),
    ]);
    let (name, mut client) = state().await;
    let accounts = loss_accounts();
    let (ports, with) = ((&engine, &world), (accounts.as_slice(), &[][..]));
    let done = replay(&old, last, &phone, ports, &mut client, with)
        .await
        .unwrap();
    assert_eq!(done.losses, 0);
    let admin = connect("postgres", &name).await;
    admin
        .execute("INSERT INTO recovery.exit VALUES ('bank')", &[])
        .await
        .unwrap();
    let seen = compare_exit(&client, &world, "bank").await.unwrap();
    assert_eq!(seen.unexplained, ["b-2"]);
    // The statement now gives the claimed reference to the other movement, and that movement
    // a second reference: only one of the two can be explained by it.
    states(vec![
        gone("b-1", Some(3), 900, &to),
        gone("b-3", Some(3), 900, &to),
    ]);
    let seen = compare_exit(&client, &world, "bank").await.unwrap();
    assert_eq!(seen.unexplained, ["b-1"]);
}

// Verifies: RCV-008.
#[tokio::test]
async fn a_loss_is_never_booked_to_a_customer() {
    let (phone, world, engine) = (Phone::new(), World::default(), Cell::default());
    let (old, last) = stolen(&phone, &world);
    let (_, mut client) = state().await;
    let ports = (&engine, &world);
    // Without a loss account nothing that left is booked anywhere.
    let none = (&[][..], &[][..]);
    let refused = replay(&old, last, &phone, ports, &mut client, none).await;
    assert_eq!(refused, Err(Fault::Differs));
    // A wallet named as the loss account.
    let (_, mut client) = state().await;
    let engine = Cell::default();
    let wallet = [("ETB".to_owned(), uuid(B))];
    let with = (&wallet[..], &[][..]);
    let ports = (&engine, &world);
    let refused = replay(&old, last, &phone, ports, &mut client, with).await;
    assert_eq!(refused, Err(Fault::Database));
    assert_eq!(engine.money(B), 0);
    // And what left through a wallet's account.
    let (_, mut client) = state().await;
    let engine = Cell::default();
    let mut through = gone("b-9", None, 5, "somewhere");
    through.clearing = uuid(B);
    world
        .left
        .lock()
        .unwrap()
        .insert("bank".into(), vec![through]);
    let accounts = loss_accounts();
    let with = (accounts.as_slice(), &[][..]);
    let ports = (&engine, &world);
    let refused = replay(&old, last, &phone, ports, &mut client, with).await;
    assert_eq!(refused, Err(Fault::Database));
    assert_eq!(engine.money(B), 0);
    // The role of the program cannot either.
    let (loss, house, wallet) = (uuid(LOSS), uuid(HOUSE), uuid(A));
    let book = |from: &str, through: &str| {
        format!(
            "INSERT INTO recovery.loss VALUES ('x/{from}{through}', '{from}', '{through}', 1, 'ETB', false)"
        )
    };
    for sql in [
        book(&wallet, &house),
        book(&loss, &wallet),
        book(&house, &house),
        format!(
            "INSERT INTO recovery.account VALUES ('{}', 'x', 'ETB', true)",
            uuid(77)
        ),
        format!("UPDATE recovery.account SET loss = true, owner = NULL WHERE id = '{wallet}'"),
        "DELETE FROM recovery.loss".to_owned(),
        "DELETE FROM recovery.claim".to_owned(),
        "UPDATE recovery.claim SET reference = 'y'".to_owned(),
    ] {
        assert!(client.execute(&sql, &[]).await.is_err(), "{sql}");
    }
    client.execute(&book(&loss, &house), &[]).await.unwrap();
}

fn tracked() -> Vec<Tracked> {
    let of = |table: &str, attribute, key: &[&str]| Tracked {
        table: table.into(),
        attribute,
        party: "party_id".into(),
        key: key.iter().map(|k| (*k).to_owned()).collect(),
        value: "value".into(),
        proof: "proof".into(),
        at_ms: "at_ms".into(),
    };
    vec![
        of("party.phone", Attribute::Phone, &[]),
        of("party.pin", Attribute::Pin, &[]),
        of("party.address", Attribute::Address, &[]),
        of("pricing.own_limits", Attribute::Limit, &["period"]),
        of("consent.record", Attribute::Consent, &["purpose"]),
    ]
}

/// A genuine PIN proof of `party` over this change.
fn pin_proof(party: &str, what: Attribute, key: &str, value: &str, purpose: PinPurpose) -> String {
    let body = PinProof {
        subject: w(party),
        purpose,
        signed_hash: change_hash(&w(CELL), party, what, key, value).unwrap(),
        channel: PinChannel::App,
        device: w("device-1"),
        set_at: Instant::from_millis(1).unwrap(),
        set_by: PinWay::First,
    };
    let at = |ms| Instant::from_millis(ms).unwrap();
    let id = Hash::of(format!("{party}{key}{value}").as_bytes());
    let id = format!("pin-{}", hex(&id.as_bytes()[..8]));
    let statement = stamp(CELL, "pin")
        .sign(&TestKey::new("pin", 4), &id, (at(1000), at(301_000)), &body)
        .unwrap();
    let veiled: Vec<u8> = statement.bytes().map(|b| b ^ 0x5a).collect();
    format!("\\x{}", hex(&veiled))
}

fn change(table: &'static str, party: &str, value: &str, proof: Option<&str>) -> Row {
    let mut columns = vec![
        ("party_id", party.to_owned()),
        ("value", value.to_owned()),
        ("at_ms", "2000".to_owned()),
    ];
    if let Some(proof) = proof {
        columns.push(("proof", proof.to_owned()));
    }
    if table == "pricing.own_limits" {
        columns.push(("period", "day".to_owned()));
    }
    if table == "consent.record" {
        columns.push(("purpose", "marketing".to_owned()));
    }
    (table, "update", columns)
}

fn value(all: &[Profile], party: &str, what: Attribute) -> (Option<String>, bool) {
    let found = all
        .iter()
        .find(|p| p.party == party && p.attribute == what)
        .unwrap();
    (found.value.clone(), found.ask)
}

// Verifies: RCV-009.
#[tokio::test]
async fn a_change_without_a_genuine_proof_is_undone_and_the_person_is_asked() {
    use Attribute::{Address, Consent, Limit, Phone as Number, Pin};
    use PinPurpose::{Approve, Change};
    let (phone, world, engine) = (Phone::new(), World::default(), Cell::default());
    let mut old = Old::new(Memory::default());
    salary(&mut old, &world);
    let first = pin_proof(PAYER, Number, "", "+251911000001", Approve);
    old.tx(&[change("party.phone", PAYER, "+251911000001", Some(&first))]);
    let second = pin_proof(PAYER, Number, "", "+251911000002", Approve);
    old.tx(&[change("party.phone", PAYER, "+251911000002", Some(&second))]);
    // The intruder: without proof, with the proof of another value, and with an old proof again.
    old.tx(&[change("party.phone", PAYER, "+251911666666", None)]);
    old.tx(&[change("party.phone", PAYER, "+251911666667", Some(&second))]);
    old.tx(&[change("party.phone", PAYER, "+251911000001", Some(&first))]);
    // The PIN with a proof for an approval; a limit with the proof of another person.
    let pin = pin_proof(PAYER, Pin, "", "v2", Approve);
    old.tx(&[change("party.pin", PAYER, "v2", Some(&pin))]);
    let limit = pin_proof(PAYER, Limit, "day", "100", Approve);
    old.tx(&[change("pricing.own_limits", PAYER, "100", Some(&limit))]);
    let foreign = pin_proof(PAYEE, Limit, "day", "999999", Approve);
    old.tx(&[change(
        "pricing.own_limits",
        PAYER,
        "999999",
        Some(&foreign),
    )]);
    // Without any intruder.
    let consent = pin_proof(PAYEE, Consent, "marketing", "refused", Approve);
    old.tx(&[change("consent.record", PAYEE, "refused", Some(&consent))]);
    let secret = pin_proof(PAYEE, Pin, "", "v1", Change);
    old.tx(&[change("party.pin", PAYEE, "v1", Some(&secret))]);
    // A proof that had run out when the change was made, and none with a time.
    let late = pin_proof(PAYEE, Address, "", "Street 1", Approve);
    let mut row = change("party.address", PAYEE, "Street 1", Some(&late));
    row.2[2].1 = "900000".into();
    old.tx(&[row]);
    let last = old.seal(CELL);
    let (_, mut client) = state().await;
    let (tracked, ports) = (tracked(), (&engine, &world));
    let with = (&[][..], tracked.as_slice());
    let done = replay(&old, last, &phone, ports, &mut client, with)
        .await
        .unwrap();
    let all = engine.values.lock().unwrap().clone();
    let some = |v: &str| Some(v.to_owned());
    assert_eq!(value(&all, PAYER, Number), (some("+251911000002"), true));
    assert_eq!(value(&all, PAYER, Pin), (None, true));
    assert_eq!(value(&all, PAYER, Limit), (some("100"), true));
    assert_eq!(value(&all, PAYEE, Consent), (some("refused"), false));
    assert_eq!(value(&all, PAYEE, Pin), (some("v1"), false));
    assert_eq!(value(&all, PAYEE, Address), (None, true));
    let asked = |party: &str, what: &str| (party.to_owned(), what.to_owned());
    let expected = [
        asked(PAYER, "limit"),
        asked(PAYER, "phone"),
        asked(PAYER, "pin"),
        asked(PAYEE, "address"),
    ];
    assert_eq!(done.ask, expected);
}
