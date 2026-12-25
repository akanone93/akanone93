// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every signal of security §5, on its way to the watch.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]

mod support;

use kit_class::Secret;
use kit_contract::EntityRef;
use kit_errors::{Failure, GeneralError};
use kit_record::{AddressKey, Courier, Record, Severity, Signal};
use kit_testdb::TestDb;
use support::{MIGRATIONS, PATIENCE, Tickets, Watch, context, journal, write};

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

// Verifies: SCR-120, PRF-012.
#[tokio::test(flavor = "multi_thread")]
async fn each_signal_reaches_the_watch() {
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

    let watch = Watch::default();
    let courier = Courier::new(watch.clone(), PATIENCE);
    courier.deliver(&mut ctx, Tickets).await.unwrap();

    let at_watch = watch.of(&journal.chain::<Tickets>());
    assert_eq!(at_watch.len(), Signal::ALL.len() + 1);
    for (signal, entry) in Signal::ALL.iter().zip(&at_watch[1..]) {
        let code = signal.code();
        assert!(entry.body.contains(&format!("\"op\":\"{code}\"")), "{code}");
        for name in [
            "part",
            "instance",
            "build",
            "principal",
            "subjects",
            "result",
            "trace",
        ] {
            assert!(
                entry.body.contains(&format!("\"{name}\":")),
                "{code}: {name}"
            );
        }
    }
    let told: Vec<&String> = at_watch.iter().map(|e| &e.body).collect();
    assert!(!format!("{told:?}").contains(address));
}
