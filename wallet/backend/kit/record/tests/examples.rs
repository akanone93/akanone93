// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The examples that the watch reads in its own tests: bytes that this crate really wrote, with
//! the values of the clock and of the request set to fixed ones. Both sides fail if the form of
//! a record drifts. `WALLET_WRITE_EXAMPLES=1` writes the file anew.
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    clippy::arithmetic_side_effects,
    reason = "a failed step stops the test; the test reads its surroundings and starts programs; small fixed numbers, and an overflow stops the test"
)]

mod support;

use kit_class::Secret;
use kit_contract::{EntityRef, Module};
use kit_errors::{Failure, GeneralError};
use kit_record::{AddressKey, Courier, Entry, Kind, Op, Peer, Purpose, Record, Signal};
use kit_testdb::TestDb;
use proofs::{Hash, Object, Value};
use support::{MIGRATIONS, PATIENCE, Tickets, Watch, context, journal, write};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/examples.jsonl");

fn fixed(entry: &Entry, prev: Hash) -> Entry {
    let mut body = Object::read(entry.body.as_bytes(), 65_536).unwrap();
    for (name, value) in [
        ("at", "1700000000000".to_owned()),
        ("cause", "c".repeat(32)),
        ("trace", "05".repeat(16)),
    ] {
        if body.take(name).is_some() {
            body.put(name, Value::Text(value)).unwrap();
        }
    }
    Entry {
        seq: entry.seq,
        prev,
        body: body.write(),
    }
}

fn records() -> Vec<Record> {
    let who = EntityRef::parse("pty_01h455vb4pex5vsknk084sn02q").unwrap();
    let key = AddressKey::new(&Secret::new([3; 32]));
    let kinds = [
        Kind::Stop,
        Kind::Call,
        Kind::Denied,
        Kind::Read,
        Kind::Change,
        Kind::Key,
        Kind::Permit,
        Kind::Outside,
        Kind::Staff,
        Kind::Config,
        Kind::Decoy,
    ];
    let mut all: Vec<Record> = kinds
        .into_iter()
        .map(|kind| Record::new(kind, Op::job("things.run")))
        .collect();
    let (module, name) = Module::ALL
        .iter()
        .find_map(|m| m.purposes().first().map(|p| (*m, *p)))
        .unwrap();
    all.push(
        Record::new(Kind::Read, Op::job("things.read"))
            .peer(Peer::part("guard").unwrap())
            .principal(who.clone())
            .subject(who.clone())
            .purpose(Purpose::of(module, name).unwrap())
            .result(Failure::from(GeneralError::NotAllowed).code())
            .size(7)
            .source(key.mark("203.0.113.77")),
    );
    let many = (0..21).fold(Record::new(Kind::Read, Op::job("things.read")), |r, _| {
        r.subject(who.clone())
    });
    all.push(many);
    all.push(Record::signal(Signal::CallReplayed));
    all
}

// Verifies: PRF-012, SAF-001.
#[tokio::test]
async fn the_examples_of_the_watch_are_what_is_written() {
    let db = TestDb::new(MIGRATIONS).await;
    let mut ctx = context(&db);
    let journal = journal(1);
    write(&mut ctx, Tickets, journal, &records()).await.unwrap();
    let watch = Watch::default();
    let courier = Courier::new(watch.clone(), PATIENCE);
    courier.deliver(&mut ctx, Tickets).await.unwrap();
    let mut prev = Hash::from([0; 32]);
    let mut text = String::new();
    for entry in watch.of(&journal.chain::<Tickets>()) {
        let entry = fixed(&entry, prev);
        prev = entry.hash().unwrap();
        text.push_str(&entry.write().unwrap());
        text.push('\n');
    }
    if std::env::var_os("WALLET_WRITE_EXAMPLES").is_some() {
        std::fs::write(FILE, &text).unwrap();
    }
    assert_eq!(std::fs::read_to_string(FILE).unwrap(), text);
}
