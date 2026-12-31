// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `payments` as a running program: its job brings the billers of a release into the catalogue.

#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::format_collect,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::similar_names,
    clippy::too_many_lines,
    reason = "a test of a whole program may stop"
)]

mod harness;
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::time::Duration;

use harness::{CAUSE, HOUSE, Installation};
use kit_contract::Module;
use kit_db::Migration;
use kit_testdb::TestDb;
use serde_json::json;

async fn until(what: &str, yes: impl Fn() -> bool) {
    for _ in 0..200 {
        if yes() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never: {what}");
}

async fn database(own: &[Migration], schema: &str) -> TestDb {
    let kit = [
        kit_request::PASS_MIGRATION,
        kit_record::RECORD_MIGRATION,
        kit_request::COPIES_MIGRATION,
        kit_program::applied::APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit.into_iter().chain(own.iter().copied()).collect();
    let db = TestDb::new(&all).await;
    let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
    db.psql("postgres", &["BEGIN", CAUSE, &limit, "COMMIT"])
        .unwrap();
    db
}

// Verifies: PMT-001, PMT-003, CFG-001.
#[tokio::test(flavor = "multi_thread")]
async fn the_billers_of_a_release_come_into_the_catalogue() {
    let db = database(payments::MIGRATIONS, "payment").await;
    let binary = env!("CARGO_BIN_EXE_service");
    let own = Installation::new(&db, Module::Payments, binary, HOUSE).await;
    let (_watch, orders, key) = watch::serve(&db, &own.folder.join("watch"), &own.authority);
    std::fs::write(own.folder.join("keys/watch"), key).unwrap();
    let conf = own.folder.join("service.conf");
    let before = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(&conf, format!("{before}watch.address = {orders}\n")).unwrap();
    let biller = json!({"kind": "bill", "currencyCode": "ETB", "category": "water",
        "region": "north", "names": [{"language": "en", "text": "City water"}],
        "amountRule": {"kind": "range", "partialAllowed": true, "overpayAllowed": false},
        "fields": [{"key": "meter", "labels": [{"language": "en", "text": "Meter"}],
            "type": "digits", "minLength": 8, "maxLength": 8, "checkRule": "none",
            "identifies": true}]});
    own.configured
        .release_with("", &[("billers", "water", &biller.to_string())]);
    let _child = own.start();
    until("the catalogue", || {
        db.ask("SELECT string_agg(external_code || ' ' || source, ',') FROM payment.biller")
            == "water institution"
    })
    .await;
}
