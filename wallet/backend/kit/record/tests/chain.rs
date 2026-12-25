// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The chain of an instance: what is written, what the database refuses, and what the watch gets.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]

mod support;

use std::sync::atomic::Ordering;

use kit_contract::EntityRef;
use kit_db::{Cause, DbError, check_queries};
use kit_record::{
    Courier, DeliveryFault, Entry, Journal, Kind, MarkSigner, Op, Record, forget_records,
    record_checks,
};
use kit_testdb::TestDb;
use proofs::{CellId, Hash, Value, Word as _};
use support::{
    DOWN, MIGRATIONS, PATIENCE, SILENT, Small, Tickets, UP, Watch, context, journal, write,
};

fn call(number: u64) -> Record {
    Record::new(Kind::Call, Op::job("tickets.use")).size(number)
}

fn member(entry: &Entry, name: &str) -> Option<String> {
    match entry.members().unwrap().take(name) {
        Some(Value::Text(text)) => Some(text),
        Some(Value::List(list)) => Some(list.join(",")),
        None => None,
    }
}

/// Runs a statement as the writing role of the module, under a cause, as a taken-over part would.
fn forge(db: &TestDb, statement: &str) -> Result<String, String> {
    let zero = "decode(repeat('00', 32), 'hex')";
    let cause = format!(
        "SELECT kit.open_cause('x', {zero}, 'a.B', decode(repeat('00', 16), 'hex'), {zero}, \
         'maker', NULL, NULL)"
    );
    db.psql(
        "maker",
        &[
            "BEGIN",
            &cause,
            "SET ROLE tickets_write",
            statement,
            "COMMIT",
        ],
    )
}

struct Signer;

impl MarkSigner for Signer {
    fn sign(&self, content: &[u8]) -> Option<Vec<u8>> {
        Some(content.iter().rev().copied().collect())
    }
}

// Verifies: PRF-012, SCR-160, SCR-054.
#[tokio::test(flavor = "multi_thread")]
async fn a_record_stands_and_falls_with_what_it_records() {
    let db = TestDb::new(MIGRATIONS).await;
    let mut ctx = context(&db);
    let found = check_queries(&mut ctx, &record_checks::<Tickets>()).await;
    assert_eq!(found, Ok(vec![]));
    let journal = journal(1);
    let ids: Vec<EntityRef> = (0..21)
        .map(|i| EntityRef::parse(&format!("pty_01h455vb4pex5vsknk084sn{:03}", 100 + i)).unwrap())
        .collect();
    let few = ids
        .iter()
        .take(2)
        .fold(call(1), |r, id| r.subject(id.clone()));
    let many = ids.iter().fold(call(2), |r, id| r.subject(id.clone()));

    let failed: Result<(), DbError> = ctx
        .transaction_boxed(Cause::operation("tickets.Use"), |tx| {
            Box::pin(async move {
                journal.write(tx, Tickets, &call(9)).await?;
                Err(DbError::Replaced)
            })
        })
        .await;
    assert_eq!(failed, Err(DbError::Replaced));
    assert_eq!(db.ask("SELECT count(*) FROM tickets.kit_records"), "0");

    write(&mut ctx, Tickets, journal, &[few, many])
        .await
        .unwrap();
    let watch = Watch::default();
    let courier = Courier::new(watch.clone(), PATIENCE);
    assert_eq!(courier.deliver(&mut ctx, Tickets).await, Ok(3));
    let chain = journal.chain::<Tickets>();
    let got = watch.of(&chain);
    let kinds: Vec<_> = got.iter().map(|e| member(e, "kind").unwrap()).collect();
    assert_eq!(kinds, ["start", "call", "call"]);
    for name in ["part", "instance", "build", "op", "peer", "at", "trace"] {
        assert!(got.iter().all(|e| member(e, name).is_some()), "{name}");
    }
    assert_eq!(got[1].prev, got[0].hash().unwrap());
    assert_eq!(member(&got[1], "subjects").unwrap().split(',').count(), 2);
    assert_eq!(member(&got[2], "subjects"), None);
    assert_eq!(member(&got[2], "number"), Some("21".to_owned()));
    assert_eq!(courier.deliver(&mut ctx, Tickets).await, Ok(0));

    // What names a person by accident is refused, not written.
    for name in ["user.0911223344", "Abebe Bikila", "a\nb", ""] {
        let record = Record::new(Kind::Call, Op::job(name));
        let refused = write(&mut ctx, Tickets, journal, &[record]).await;
        assert!(refused.is_err(), "{name}");
    }
    assert!(Journal::new("mallory", [0; 16], kit_db::Digest::new([0; 32])).is_none());

    let mark = courier
        .mark(&mut ctx, Tickets, &journal, &Signer, &cell())
        .await
        .unwrap()
        .unwrap();
    assert_eq!((mark.seq, mark.hash), (3, got[2].hash().unwrap()));
    let signed = format!(
        "mark engine {chain} 3 {} {} {}",
        mark.hash.write(),
        mark.at.write(),
        cell().write()
    );
    let marks = watch.marks.lock().unwrap();
    assert_eq!(marks[0].1, signed.bytes().rev().collect::<Vec<_>>());
}

fn cell() -> CellId {
    CellId::read("cel_01h455vb4pex5vsknk084sn02q").unwrap()
}

// Verifies: PRF-012, PRF-011.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_refuses_a_record_left_out_changed_added_or_begun_again() {
    let db = TestDb::new(MIGRATIONS).await;
    let mut ctx = context(&db);
    let journal = journal(2);
    write(&mut ctx, Tickets, journal, &[call(1), call(2)])
        .await
        .unwrap();
    let chain = journal.chain::<Tickets>();
    let head = |column: &str| db.ask(&format!("SELECT {column} FROM tickets.kit_chains"));
    let before = (head("seq"), head("encode(hash, 'hex')"));
    assert!(forge(&db, "UPDATE tickets.kit_chains SET sent = sent").is_ok());

    let second = db.ask("SELECT entry FROM tickets.kit_records WHERE seq = 2");
    let second = Entry::read(&second).unwrap();
    let last = db.ask("SELECT entry FROM tickets.kit_records WHERE seq = 3");
    let last = Entry::read(&last).unwrap().hash().unwrap();
    let put = |seq: u64, prev: Hash, kind: &str| {
        let body = second.body.replace("\"call\"", &format!("\"{kind}\""));
        let entry = Entry { seq, prev, body }.write().unwrap();
        forge(
            &db,
            &format!(
                "INSERT INTO tickets.kit_records (chain, seq, kind, entry) \
                 VALUES ('{chain}', {seq}, '{kind}', '{entry}')"
            ),
        )
    };
    let refused = |result: Result<String, String>, why: &str| {
        let answer = result.expect_err(why);
        assert!(
            answer.contains("WC003") || answer.contains(why),
            "{why}: {answer}"
        );
    };
    refused(put(5, last, "call"), "does not follow");
    refused(put(4, second.prev, "call"), "does not follow");
    refused(put(3, second.prev, "call"), "does not follow");
    refused(put(1, Hash::from([0; 32]), "start"), "does not follow");
    refused(put(4, last, "start"), "does not follow");
    for (statement, why) in [
        (
            "UPDATE tickets.kit_records SET entry = entry || ' '",
            "not changed",
        ),
        ("DELETE FROM tickets.kit_records", "not yet delivered"),
        ("TRUNCATE tickets.kit_records", "denied"),
        (
            "UPDATE tickets.kit_chains SET seq = seq + 1",
            "without its record",
        ),
        ("UPDATE tickets.kit_chains SET seq = 0", "turned back"),
        (
            "UPDATE tickets.kit_chains SET sent = seq + 1",
            "turned back",
        ),
        ("DELETE FROM tickets.kit_chains", "denied"),
        (
            "UPDATE tickets.kit_record_limit SET waiting = 999999999",
            "denied",
        ),
    ] {
        refused(forge(&db, statement), why);
    }
    assert_eq!((head("seq"), head("encode(hash, 'hex')")), before);
}

// Verifies: PRF-012, SCR-121.
#[tokio::test(flavor = "multi_thread")]
async fn the_watch_gets_everything_in_order_after_faults_and_restarts() {
    let db = TestDb::new(MIGRATIONS).await;
    let mut ctx = context(&db);
    let (old, new) = (journal(3), journal(4));
    let watch = Watch::default();
    let courier = Courier::new(watch.clone(), PATIENCE);
    write(&mut ctx, Tickets, old, &[call(1)]).await.unwrap();

    // Silent for as long as anybody waits: the part goes on writing.
    for mode in [SILENT, DOWN] {
        watch.mode.store(mode, Ordering::SeqCst);
        assert_eq!(
            courier.deliver(&mut ctx, Tickets).await,
            Err(DeliveryFault::Link)
        );
        write(&mut ctx, Tickets, new, &[call(2)]).await.unwrap();
    }
    watch.mode.store(UP, Ordering::SeqCst);
    assert_eq!(courier.deliver(&mut ctx, Tickets).await, Ok(5));
    let (old_chain, new_chain) = (old.chain::<Tickets>(), new.chain::<Tickets>());
    assert_eq!(watch.of(&old_chain).len(), 2);
    assert_eq!(watch.of(&new_chain).len(), 3);

    // A watch that was restored and lost the end gets it again from where it stands.
    watch
        .chains
        .lock()
        .unwrap()
        .get_mut(&new_chain)
        .unwrap()
        .truncate(1);
    write(&mut ctx, Tickets, new, &[call(3)]).await.unwrap();
    assert_eq!(courier.deliver(&mut ctx, Tickets).await, Ok(3));
    assert_eq!(watch.of(&new_chain).len(), 4);

    // Another history under the same name is an alarm, not something to overwrite.
    write(&mut ctx, Tickets, new, &[call(4)]).await.unwrap();
    let held = watch.of(&new_chain);
    let mut other = held.clone();
    other[3].body = other[3].body.replace("\"3\"", "\"8\"");
    watch
        .chains
        .lock()
        .unwrap()
        .insert(new_chain.clone(), other);
    assert_eq!(
        courier.deliver(&mut ctx, Tickets).await,
        Err(DeliveryFault::Differs)
    );
    let mut longer = held;
    for _ in 0..2 {
        let top = longer.last().unwrap();
        let next = Entry {
            seq: top.seq + 1,
            prev: top.hash().unwrap(),
            body: top.body.clone(),
        };
        longer.push(next);
    }
    watch.chains.lock().unwrap().insert(new_chain, longer);
    assert_eq!(
        courier.deliver(&mut ctx, Tickets).await,
        Err(DeliveryFault::Ahead)
    );

    // What the watch holds may be removed here.
    let removed = ctx
        .transaction_boxed(Cause::job("kit.forget"), |tx| {
            let chain = old_chain.clone();
            Box::pin(async move { forget_records(tx, Tickets, &chain).await })
        })
        .await;
    assert_eq!(removed, Ok::<_, DbError>(2));
}

// Verifies: SCR-121.
#[tokio::test(flavor = "multi_thread")]
async fn a_full_chain_refuses_work_and_still_takes_signals() {
    let db = TestDb::new(MIGRATIONS).await;
    let mut ctx = context(&db);
    let journal = journal(5);
    let signal = || Record::signal(kit_record::Signal::RateLimitBurst);
    for number in 0..3 {
        write(&mut ctx, Small, journal, &[call(number)])
            .await
            .unwrap();
    }
    let full = write(&mut ctx, Small, journal, &[call(3)]).await;
    assert_eq!(full, Err(DbError::NotAllowed));
    write(&mut ctx, Small, journal, &[signal(), signal()])
        .await
        .unwrap();
    let full = write(&mut ctx, Small, journal, &[signal()]).await;
    assert_eq!(full, Err(DbError::NotAllowed));
    let courier = Courier::new(Watch::default(), PATIENCE);
    assert_eq!(courier.deliver(&mut ctx, Small).await, Ok(6));
    write(&mut ctx, Small, journal, &[call(4)]).await.unwrap();
}

// Verifies: PRF-012, SCR-054.
#[tokio::test(flavor = "multi_thread")]
async fn writers_at_the_same_moment_make_one_chain_without_a_gap() {
    let db = TestDb::new(MIGRATIONS).await;
    let journal = journal(6);
    let one = |number: u64| {
        let mut ctx = context(&db);
        async move {
            for round in 0..5 {
                write(&mut ctx, Tickets, journal, &[call(number * 10 + round)])
                    .await
                    .unwrap();
            }
        }
    };
    tokio::join!(one(1), one(2), one(3), one(4));
    let (watch, mut first, mut second) = (Watch::default(), context(&db), context(&db));
    let courier = Courier::new(watch.clone(), PATIENCE);
    // Two couriers at once: one may be refused as a repeat; nothing is lost or taken twice.
    let (a, b) = tokio::join!(
        courier.deliver(&mut first, Tickets),
        courier.deliver(&mut second, Tickets)
    );
    for result in [a, b] {
        assert!(
            matches!(result, Ok(_) | Err(DeliveryFault::Link)),
            "{result:?}"
        );
    }
    courier.deliver(&mut first, Tickets).await.unwrap();
    assert_eq!(watch.of(&journal.chain::<Tickets>()).len(), 21);
}
