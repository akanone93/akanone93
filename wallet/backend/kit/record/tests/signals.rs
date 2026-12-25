// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every signal of security §5, at the watch and at the monitoring of the institution.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]

mod support;

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

use kit_class::Secret;
use kit_contract::EntityRef;
use kit_db::{Cause, DbError, Owner as _};
use kit_errors::{Failure, GeneralError};
use kit_record::{
    AddressKey, Courier, Entry, ForwardFault, Forwarder, Record, Severity, Signal, forget_records,
    frame,
};
use kit_testdb::TestDb;
use proofs::{Object, Value};
use support::{
    DOWN, LOSES, MIGRATIONS, Monitoring, PATIENCE, SILENT, Tickets, UP, Watch, context, finding,
    journal, write,
};

const DOCUMENT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../docs/security.md"
));

// Verifies: SCR-120.
#[test]
fn the_list_is_that_of_the_document() {
    let section = DOCUMENT.split("\n## 5. Security signals").nth(1).unwrap();
    let section = section.split("\n## 6.").next().unwrap();
    let rows: Vec<(String, Severity)> = section
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let code = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
            let severity = match *cells.get(3)? {
                "highest" => Severity::Highest,
                "high" => Severity::High,
                "medium" => Severity::Medium,
                "low" => Severity::Low,
                _ => return None,
            };
            Some((code.to_owned(), severity))
        })
        .collect();
    let own: Vec<(String, Severity)> = Signal::ALL
        .iter()
        .map(|s| (s.code().to_owned(), s.severity()))
        .collect();
    assert_eq!(own, rows);
    for (signal, below, from) in [
        (Signal::CallRefused, 19, 20),
        (Signal::FileRefused, 4, 5),
        (Signal::CallbackRefused, 9, 10),
    ] {
        assert_eq!(signal.severity_at(below), Severity::Medium);
        assert_eq!(signal.severity_at(from), Severity::High);
    }
}

// Verifies: SCR-120, SCR-121, PRF-012.
#[tokio::test(flavor = "multi_thread")]
async fn each_signal_reaches_the_watch_and_the_monitoring() {
    let db = TestDb::new(MIGRATIONS).await;
    let mut ctx = context(&db);
    let journal = journal(1);
    let who = EntityRef::parse("pty_01h455vb4pex5vsknk084sn02q").unwrap();
    let address = "203.0.113.77";
    let key = AddressKey::new(&Secret::new([3; 32]));
    let records: Vec<Record> = Signal::ALL
        .iter()
        .map(|signal| {
            Record::signal(*signal)
                .principal(who.clone())
                .subject(who.clone())
                .result(Failure::from(GeneralError::NotAllowed).code())
                .trace([5; 16])
                .source(key.mark(address))
        })
        .collect();
    write(&mut ctx, Tickets, journal, &records).await.unwrap();

    let (watch, monitoring) = (Watch::default(), Monitoring::default());
    let courier = Courier::new(watch.clone(), PATIENCE);
    let forwarder = Forwarder::new(monitoring.clone(), [1; 16], PATIENCE);
    courier.deliver(&mut ctx, Tickets).await.unwrap();
    let all = Signal::ALL.len();
    assert_eq!(forwarder.forward(&mut ctx, Tickets).await, Ok(all));

    let at_watch = watch.of(&journal.chain::<Tickets>());
    let findings = monitoring.findings();
    assert_eq!((at_watch.len(), findings.len()), (all + 1, all));
    for ((signal, entry), found) in Signal::ALL.iter().zip(&at_watch[1..]).zip(&findings) {
        let code = signal.code();
        assert!(entry.body.contains(&format!("\"op\":\"{code}\"")), "{code}");
        assert_eq!(found["finding_info"]["title"], code);
        assert_eq!(found["class_uid"], 2004);
        assert!(found["time"].as_u64().unwrap() > 0);
        for name in [
            "part",
            "instance",
            "build",
            "principal",
            "subjects",
            "result",
            "trace",
        ] {
            assert!(!found["unmapped"][name].is_null(), "{code}: {name}");
        }
    }
    let told = format!(
        "{:?}{:?}",
        monitoring.all(),
        at_watch.iter().map(|e| &e.body).collect::<Vec<_>>()
    );
    assert!(!told.contains(address));
}

// Verifies: SCR-121.
// Example: SCR-121/a.
#[tokio::test(flavor = "multi_thread")]
async fn signals_wait_while_the_target_is_away_and_then_arrive_in_order() {
    const MANY: u64 = 5_000;
    let db = TestDb::new(MIGRATIONS).await;
    let mut ctx = context(&db);
    let journal = journal(2);
    let monitoring = Monitoring::default();
    let forwarder = Forwarder::new(monitoring.clone(), [1; 16], PATIENCE);
    monitoring.mode.store(SILENT, Ordering::SeqCst);
    for hundred in 0..MANY / 100 {
        let records: Vec<Record> = (hundred * 100..(hundred + 1) * 100)
            .map(|n| Record::signal(Signal::CallRefused).size(n))
            .collect();
        write(&mut ctx, Tickets, journal, &records).await.unwrap();
        if hundred == 1 {
            let away = forwarder.forward(&mut ctx, Tickets).await;
            assert_eq!(away, Err(ForwardFault::Target));
        }
    }
    monitoring.mode.store(DOWN, Ordering::SeqCst);
    let away = forwarder.forward(&mut ctx, Tickets).await;
    assert_eq!(away, Err(ForwardFault::Target));

    // The watch has them already; nothing that the monitoring lacks can be removed.
    Courier::new(Watch::default(), PATIENCE)
        .deliver(&mut ctx, Tickets)
        .await
        .unwrap();
    let chain = journal.chain::<Tickets>();
    let removed = ctx
        .transaction_boxed(Cause::job("kit.forget"), |tx| {
            let chain = chain.clone();
            Box::pin(async move { forget_records(tx, Tickets, &chain).await })
        })
        .await;
    assert_eq!(removed, Ok::<_, DbError>(1), "only the start");

    monitoring.mode.store(UP, Ordering::SeqCst);
    let sent = forwarder.forward(&mut ctx, Tickets).await;
    assert_eq!(sent, Ok(usize::try_from(MANY).unwrap()));
    let sizes: Vec<String> = monitoring
        .findings()
        .iter()
        .map(|f| f["unmapped"]["size"].as_str().unwrap().to_owned())
        .collect();
    let wanted: Vec<String> = (0..MANY).map(|n| n.to_string()).collect();
    assert_eq!(sizes, wanted);
}

// Verifies: SCR-121.
#[tokio::test(flavor = "multi_thread")]
async fn two_instances_deliver_each_once_or_mark_the_repeat() {
    let db = TestDb::new(MIGRATIONS).await;
    let mut ctx = context(&db);
    let signals: Vec<Record> = (0..250)
        .map(|_| Record::signal(Signal::CallReplayed))
        .collect();
    write(&mut ctx, Tickets, journal(3), &signals)
        .await
        .unwrap();
    let monitoring = Monitoring::default();
    let one = Forwarder::new(monitoring.clone(), [1; 16], PATIENCE);
    let two = Forwarder::new(monitoring.clone(), [2; 16], PATIENCE);
    let (mut first, mut second) = (context(&db), context(&db));
    let (a, b) = tokio::join!(
        one.forward(&mut first, Tickets),
        two.forward(&mut second, Tickets)
    );
    two.forward(&mut second, Tickets).await.unwrap();
    assert!(a.is_ok() && b.is_ok());
    let uids: Vec<String> = monitoring
        .findings()
        .iter()
        .map(|f| f["finding_info"]["uid"].to_string())
        .collect();
    let apart: BTreeSet<&String> = uids.iter().collect();
    assert_eq!((uids.len(), apart.len()), (250, 250));

    // The target takes a message and its answer is lost: it comes again, marked.
    write(
        &mut ctx,
        Tickets,
        journal(3),
        &[Record::signal(Signal::KeyRefused)],
    )
    .await
    .unwrap();
    monitoring.mode.store(LOSES, Ordering::SeqCst);
    assert_eq!(
        one.forward(&mut ctx, Tickets).await,
        Err(ForwardFault::Target)
    );
    monitoring.mode.store(UP, Ordering::SeqCst);
    assert_eq!(two.forward(&mut ctx, Tickets).await, Ok(1));
    let all = monitoring.findings();
    let (lost, again) = (&all[all.len() - 2], &all[all.len() - 1]);
    assert_eq!(lost["finding_info"]["uid"], again["finding_info"]["uid"]);
    assert!(lost["unmapped"]["repeat"].is_null());
    assert_eq!(again["unmapped"]["repeat"], "true");
    assert_eq!(Tickets::MODULE.name(), "tickets");
}

// Verifies: SCR-121.
#[test]
fn no_content_begins_a_second_message() {
    let mut body = Object::new();
    for (name, value) in [
        ("op", "call_refused\n<107>1 forged"),
        ("instance", "host name\r\n99 <1>"),
        ("peer", "a\u{0}b\"}"),
        ("at", "1000"),
    ] {
        body.put(name, Value::Text(value.to_owned())).unwrap();
    }
    let entry = Entry {
        seq: 1,
        prev: proofs::Hash::from([0; 32]),
        body: body.write(),
    };
    for text in [entry.write().unwrap().as_str(), "not a record\n<1>1"] {
        let message = String::from_utf8(frame("c:1", text, false)).unwrap();
        // Checks the stated length and that no control character stands in the message.
        let found = finding(&message);
        assert_eq!(found["finding_info"]["title"], "unreadable");
        assert_eq!(found["severity_id"], 5);
        assert!(message.contains(" wallet - unreadable - {"));
    }
}
