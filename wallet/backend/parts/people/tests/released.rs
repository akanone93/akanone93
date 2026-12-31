// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `people` with a release: what it says about terms is what customers have to accept.

#![allow(
    dead_code,
    unreachable_pub,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::format_collect,
    reason = "a failed step stops the test; the test reads its surroundings and starts programs"
)]

mod harness;
#[path = "harness/watch.rs"]
mod watch;

use std::time::Duration;

use harness::configured::Configured;
use harness::{CAUSE, Installation};
use kit_contract::Module;
use kit_program::applied::APPLIED_MIGRATION;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, PASS_MIGRATION};
use kit_testdb::TestDb;

const BINARY: &str = env!("CARGO_BIN_EXE_people");

async fn database() -> TestDb {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let own = [parties::MIGRATIONS, consent::MIGRATIONS].concat();
    let all: Vec<_> = kit.into_iter().chain(own).collect();
    let db = TestDb::new(&all).await;
    for schema in ["party", "consent"] {
        let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
        db.psql("postgres", &["BEGIN", CAUSE, &limit, "COMMIT"])
            .unwrap();
    }
    db
}

/// The document of one text of terms, with a version for each day.
fn terms(versions: &[(&str, &str, &str)]) -> String {
    let texts = format!(
        r#""texts":[{{"language":"en","sha256":"{}"}}]"#,
        "ab".repeat(32)
    );
    let one = |(version, from, mode): &(&str, &str, &str)| {
        format!(r#"{{"version":"{version}","from":"{from}",{mode},{texts}}}"#)
    };
    let all: Vec<String> = versions.iter().map(one).collect();
    format!(r#"{{"purpose":"terms","versions":[{}]}}"#, all.join(","))
}

// Verifies: CNS-030, CNS-031, CFG-001.
#[tokio::test(flavor = "multi_thread")]
async fn the_terms_of_a_release_come_into_force_once_and_only_on_their_day() {
    let db = database().await;
    let installation = Installation::new(&db, Module::Parties, BINARY);
    let at = (&*installation.folder, &installation.authority);
    let (configured, followed) = Configured::new(at.0, at.1, "").await;
    let (_watch, orders, key) = watch::serve(&db, &at.0.join("watch"), at.1);
    std::fs::write(at.0.join("keys/watch"), key).unwrap();
    let conf = at.0.join("people.conf");
    let file = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(&conf, format!("{file}{followed}watch.address = {orders}\n")).unwrap();
    let notice = r#""mode":"notice""#;
    let must = r#""mode":"must_accept","acceptBy":"2099-01-01""#;
    let first = ("1", "2026-01-01", notice);
    let coming = ("3", "2098-01-01", notice);
    let _child = installation.start();
    let stored = "SELECT coalesce(string_agg(text_id || ' ' || text_version || ' ' || mode, ',' \
        ORDER BY effective_from), '') FROM consent.terms";
    let until = async |wanted: &str| {
        for _ in 0..900 {
            if db.ask(stored) == wanted {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let log = std::fs::read_to_string(at.0.join("log")).unwrap();
        panic!("never {wanted}, but {}\n{log}", db.ask(stored));
    };
    configured.release_with("", &[("terms", "general", &terms(&[first, coming]))]);
    until("general 1 notice").await;
    let second = ("2", "2026-06-01", must);
    let newer = terms(&[first, second, coming]);
    configured.release_with("", &[("terms", "general", &newer)]);
    until("general 1 notice,general 2 must_accept").await;
    // The last day counts to its end, and each version is announced once.
    let until_when = "SELECT accept_by > '2099-01-01T12:00Z' FROM consent.terms \
        WHERE text_version = '2'";
    assert_eq!(db.ask(until_when), "t");
    let told = "SELECT count(*) FROM consent.kit_outbox WHERE kind = 'consent.termsPublished.v1'";
    assert_eq!(db.ask(told), "2");
}
