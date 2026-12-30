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

use std::process::Command;

use harness::{CAUSE, Installation};
use kit_contract::Module;
use kit_program::applied::APPLIED_MIGRATION;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, PASS_MIGRATION, Part};
use kit_testdb::TestDb;

const BINARY: &str = env!("CARGO_BIN_EXE_risk-program");
const OWN: &str = "risk.currency = XTS\nrisk.homeCountry = ZZ\n";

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
    let installation = Installation::new(&db, Module::Risk, BINARY, OWN);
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
