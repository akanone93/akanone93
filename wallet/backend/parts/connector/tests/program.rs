// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real program against a real database: it becomes ready, and before the watch has
//! answered it takes no call to an external system.
#![allow(
    unreachable_pub,
    dead_code,
    missing_docs,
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

#[path = "../../people/tests/harness/mod.rs"]
mod harness;

use aws_lc_rs::hmac;
use harness::{CAUSE, Installation};
use kit_contract::Module;
use kit_program::applied::APPLIED_MIGRATION;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, PASS_MIGRATION, Part};
use kit_testdb::TestDb;

// Verifies: CNX-001.
#[tokio::test(flavor = "multi_thread")]
async fn before_the_watch_has_answered_nothing_reaches_an_external_system() {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit
        .into_iter()
        .chain(connectors::MIGRATIONS.iter().copied())
        .collect();
    let db = TestDb::new(&all).await;
    let limit = "SELECT kit.set_record_limit('connector', 1000, 2000)";
    db.psql("postgres", &["BEGIN", CAUSE, limit, "COMMIT"])
        .unwrap();
    let binary = env!("CARGO_BIN_EXE_wallet-connector");
    let installation = Installation::new(&db, Module::Connectors, binary);
    let file = installation.folder.join("people.conf");
    let settings = std::fs::read_to_string(&file).unwrap();
    // The harness writes two settings of another program.
    let settings: String = settings
        .lines()
        .filter(|line| !line.starts_with("consent."))
        .map(|line| format!("{line}\n"))
        .chain(["cell.institution = ins_01m8qedc00e008000000000001\n".to_owned()])
        .collect();
    std::fs::write(&file, settings).unwrap();
    let keys = installation.folder.join("keys");
    std::fs::write(keys.join("content"), "07".repeat(32)).unwrap();
    let identity = Part::home(Module::Identity).unwrap();
    let rules = "connector.CallDirect identity identity.SendCode 1000 party\n";
    std::fs::write(keys.join("purposes"), format!("instances 1\n{rules}")).unwrap();

    let _running = installation.start();
    let call = ("wallet.v1.ConnectorService", "CallDirect");
    let key = [("wallet-key", "00000000-0000-7000-8000-000000000001")];
    let content = r#"{"phone":"+15550100200"}"#;
    let tag = hmac::sign(
        &hmac::Key::new(hmac::HMAC_SHA256, &[7; 32]),
        content.as_bytes(),
    );
    let hash: String = tag.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let body = serde_json::json!({
        "connectorId": "sim", "operation": "GetSimStatus",
        "requestKey": "00000000-0000-7000-8000-000000000001",
        "contentHash": hash, "purpose": "sim_check", "contentParts": [content],
    })
    .to_string();
    let answer = installation
        .ask(identity, Some(Module::Identity), call, &key, &body)
        .await
        .unwrap();
    // The watch has never answered, so a stop order could be in force.
    assert_eq!(answer.status, 503);
    assert_eq!(db.ask("SELECT count(*) FROM connector.call"), "0");
}
