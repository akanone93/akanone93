// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of `risk` as a real process against a real database.

#![allow(
    dead_code,
    unreachable_pub,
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
    reason = "a test of a whole program may stop, starts processes and shares its support"
)]

#[path = "../../service/tests/harness/mod.rs"]
mod harness;
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::process::Command;

use harness::{CAUSE, Installation};
use kit_contract::Module;
use kit_program::applied::APPLIED_MIGRATION;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, PASS_MIGRATION, Part};
use kit_testdb::TestDb;

const BINARY: &str = env!("CARGO_BIN_EXE_risk-program");
const OWN: &str = "risk.currency = ETB\n";

async fn database() -> TestDb {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit
        .into_iter()
        .chain(risk::MIGRATIONS.iter().copied())
        .collect();
    let db = TestDb::new(&all).await;
    let limit = "SELECT kit.set_record_limit('risk', 1000, 2000)";
    db.psql("postgres", &["BEGIN", CAUSE, limit, "COMMIT"])
        .unwrap();
    db
}

fn denied(db: &TestDb, schema: &str) -> String {
    db.ask(&format!(
        "SELECT count(*) FROM {schema}.kit_records WHERE kind = 'denied'"
    ))
}

// Verifies: ARC-004, ARC-036, ARC-087.
#[tokio::test(flavor = "multi_thread")]
async fn risk_runs_and_refuses_a_module_without_its_line() {
    let db = database().await;
    let installation = Installation::new(&db, Module::Risk, BINARY, OWN).await;
    let child = installation.start();
    let decide = ("wallet.v1.RiskService", "Decide");
    let key = [("wallet-key", "00000000-0000-7000-8000-000000000001")];
    let movement = Part::home(Module::Movement).unwrap();
    let asked = installation
        .ask(movement, Some(Module::Movement), decide, &key)
        .await
        .unwrap();
    let body = String::from_utf8(asked.body).unwrap();
    assert_eq!(asked.status, 400, "{body}");
    // A module that the certificate does not bear.
    let claim = installation
        .ask(movement, Some(Module::Lending), decide, &key)
        .await
        .unwrap();
    assert_eq!(claim.status, 403);
    drop(child);
    let _again = installation.start();
    let still = installation
        .ask(movement, Some(Module::Lending), decide, &key)
        .await
        .unwrap();
    assert_eq!(still.status, 403);
    assert_eq!(denied(&db, "risk"), "3");
}

/// The event of a new payee as `transfers` sends it, with one field changed.
fn payee_added(id: &str, field: &str, value: &str) -> Vec<u8> {
    let mut event = serde_json::json!({
        "specversion": "1.0",
        "id": id,
        "type": "transfer.payeeAdded.v1",
        "source": format!("{}/transfers", harness::CELL),
        "subject": "pty_01m8qedc00e008000000000007",
        "time": "2026-12-01T10:00:00.000Z",
        "sequence": "1",
        "cause": "cau_01m8qedc00e008000000000003",
        "traceparent": "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
        "data": {"partyId": "pty_01m8qedc00e008000000000007", "payeeId": "pye_01m8qedc00e008000000000005", "kind": "wallet"},
    });
    if !field.is_empty() {
        event[field] = value.into();
    }
    event.to_string().into_bytes()
}

// Verifies: ARC-021, ARC-076.
#[tokio::test(flavor = "multi_thread")]
async fn an_event_is_taken_once_and_only_from_the_part_of_its_module() {
    let db = database().await;
    let installation = Installation::new(&db, Module::Risk, BINARY, OWN).await;
    let _child = installation.start();
    let deliver = ("wallet.v1.EventService", "Deliver");
    let part = |module| Part::home(module).unwrap();
    let good = payee_added("evt_01m8qedc00e008000000000001", "", "");
    let send = |from: Module, body: Vec<u8>| {
        let installation = &installation;
        async move {
            let sent = installation.ask_with(part(from), None, deliver, &[], &body);
            sent.await.map(|answer| answer.status)
        }
    };
    let noted = || db.ask("SELECT count(*) FROM risk.kit_inbox");
    // Another module, another cell, another module in the source, and no event at all.
    let forged = [
        (Module::Agents, good.clone()),
        (
            Module::Transfers,
            payee_added(
                "evt_01m8qedc00e008000000000001",
                "source",
                "cel_01m8qedc00e008000000000009/transfers",
            ),
        ),
        (
            Module::Transfers,
            payee_added("evt_01m8qedc00e008000000000001", "type", "party.changed.v1"),
        ),
        (Module::Transfers, b"{}".to_vec()),
    ];
    for (from, body) in forged {
        assert_eq!(send(from, body).await, Ok(403), "{from:?}");
    }
    // A module that no document names as a sender does not get a connection.
    assert!(send(Module::Savings, good.clone()).await.is_err());
    assert_eq!(noted(), "0");
    assert_eq!(send(Module::Transfers, good.clone()).await, Ok(200));
    assert_eq!(send(Module::Transfers, good).await, Ok(200));
    assert_eq!(noted(), "1");
    let marks = db.ask("SELECT count(*) FROM risk.mark WHERE name LIKE 'payee_added:pye_%'");
    assert_eq!(marks, "1");
    // Another event with the same number is a fault of the sender and changes nothing.
    let second = payee_added("evt_01m8qedc00e008000000000002", "", "");
    assert_eq!(send(Module::Transfers, second).await, Ok(503));
    assert_eq!(noted(), "1");
    // A relation has two sides, and a party among them is rated again.
    let relation = serde_json::json!({
        "relationId": "rel_01m8qedc00e008000000000001", "kind": "owner_of",
        "fromRef": "pty_01m8qedc00e008000000000007", "toRef": "mer_01m8qedc00e008000000000001",
    });
    let mut told: serde_json::Value = serde_json::from_slice(&payee_added(
        "evt_01m8qedc00e008000000000004",
        "type",
        "party.relationAdded.v1",
    ))
    .unwrap();
    told["source"] = format!("{}/parties", harness::CELL).into();
    told["subject"] = "rel_01m8qedc00e008000000000001".into();
    told["data"] = relation;
    assert_eq!(
        send(Module::Parties, told.to_string().into_bytes()).await,
        Ok(200)
    );
    assert_eq!(noted(), "2");
}

// Verifies: RSK-015, ARC-107.
#[tokio::test(flavor = "multi_thread")]
async fn the_background_work_runs_and_its_alarm_rings_once() {
    let db = database().await;
    let installation = Installation::new(&db, Module::Risk, BINARY, OWN).await;
    let folder = installation.folder.join("watch");
    let (_watch, orders, key) = watch::serve(&db, &folder, &installation.authority);
    std::fs::write(installation.folder.join("keys/watch"), key).unwrap();
    let conf = installation.folder.join("service.conf");
    let before = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(&conf, format!("{before}watch.address = {orders}\n")).unwrap();
    let _child = installation.start();
    let rung = || {
        let log = std::fs::read_to_string(installation.folder.join("log")).unwrap();
        log.matches("risk.eventsBehind").count()
    };
    // No event has come yet, so every signal is unknown.
    for _ in 0..300 {
        if rung() > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(rung(), 1);
    // The work runs again, and the same alarm stays quiet for a while.
    tokio::time::sleep(std::time::Duration::from_secs(12)).await;
    assert_eq!(rung(), 1);
    assert_eq!(
        db.ask("SELECT count(*) FROM risk.kit_records WHERE kind = 'denied'"),
        "0"
    );
}

// Verifies: ARC-004.
#[test]
fn without_its_currency_the_program_does_not_start() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("unset");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("risk.conf");
    std::fs::write(&file, "cell.id = x\n").unwrap();
    let out = Command::new(BINARY)
        .arg(&file)
        .env_clear()
        .output()
        .unwrap();
    assert!(!out.status.success());
}

// Verifies: ARC-001.
#[test]
fn the_program_holds_only_the_crates_of_its_list() {
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "risk-part",
            "-e",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{lib}",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let mut found: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    found.sort_unstable();
    found.dedup();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../registers/parts/risk.crates"
    );
    let listed = std::fs::read_to_string(path).unwrap_or_default();
    let listed: Vec<&str> = listed.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(found, listed, "the list {path} differs");
}
