// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed releases of configuration and of the rules of `risk`.

use crate::world::{AT, AUTHOR, CAUSE, CELL, INSTITUTION, SIGNERS, hex, pair};
use configuration::ConfigEffect;
use configuration::sign::{Cell, Content, Subject};
use kit_ids::{CellId, ConfigVersionId, Instant};
use kit_testdb::TestDb;

fn run(db: &TestDb, statements: &str) {
    db.psql("postgres", &["BEGIN", CAUSE, statements, "COMMIT"])
        .unwrap();
}

fn documents() -> Vec<(&'static str, &'static str, String)> {
    let fee = r#"{"code":"std","version":1,"effectiveFrom":"2026-01-01T00:00:00.000Z","rules":[{"code":"p2p","currency":"ETB","when":[{"fact":"movement_type","in":["p2p_transfer"]}],"charges":[{"code":"transfer","kind":"fixed","amount":500,"payer":"source"}],"giveBack":"full"}]}"#;
    let limits = r#"{"code":"std","version":1,"effectiveFrom":"2026-01-01T00:00:00.000Z","limits":[],"ownGroups":[],"ownCurrency":"ETB"}"#;
    let product = r#"{"code":"main","names":{"en":"Main"},"currency":"ETB","movementTypes":["p2p_transfer"],"channels":["app"],"levels":["level1","level2"],"open":true,"fees":"std","limits":"std"}"#;
    let institution = r#"{"legalName":"A","languages":["en"],"values":{}}"#;
    vec![
        ("institution", "default", institution.to_owned()),
        ("fees", "std", fee.to_owned()),
        ("limits", "std", limits.to_owned()),
        ("products", "main", product.to_owned()),
    ]
}

/// One active release of these documents, signed by two staff persons.
pub(crate) fn seed(db: &TestDb) {
    let release = "00000000-0000-7000-8000-000000000001";
    run(db, "SELECT kit.set_record_limit('config', 1000, 2000)");
    run(db, "SELECT kit.set_record_limit('risk', 1000, 2000)");
    run(db, "SELECT kit.set_record_limit('movement', 1000, 2000)");
    for schema in ["party", "consent"] {
        let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
        run(db, &limit);
    }
    run(
        db,
        &format!(
            "INSERT INTO config.cell (institution, environment) VALUES ('{INSTITUTION}', 'test')"
        ),
    );
    run(
        db,
        &format!(
            "INSERT INTO config.release (id, title, reason, created_by) VALUES ('{release}', 'first', 'r', '{AUTHOR}')"
        ),
    );
    for (kind, name, content) in documents() {
        run(
            db,
            &format!(
                "INSERT INTO config.document_version (id, release_id, kind, name, schema_version, content, created_by, reason) VALUES (uuidv7(), '{release}', '{kind}', '{name}', 1, convert_to('{content}', 'UTF8'), '{AUTHOR}', 'r')"
            ),
        );
    }
    run(
        db,
        "INSERT INTO config.trial (kind, content_hash, run, result) SELECT kind, content_hash, 'trial', '' FROM config.member WHERE kind IN ('limits', 'fees')",
    );
    run(db, "UPDATE config.release SET state = 'checked'");
    run(
        db,
        &format!(
            "UPDATE config.release SET effect = 'loosens', change_id = uuidv7(), not_before = '{AT}'"
        ),
    );
    let found = db.ask(&format!(
        "SELECT encode(uuid_send(id), 'hex') || ' ' || encode(config.digest(id), 'hex') FROM config.release WHERE id = '{release}'"
    ));
    let (id, digest) = found.split_once(' ').unwrap();
    let id = u128::from_str_radix(id, 16).unwrap().to_be_bytes();
    let content = Subject::Release(Content {
        release: ConfigVersionId::from_bytes(id).unwrap().to_string(),
        digest: digest.to_owned(),
        not_before: Instant::parse(AT).unwrap(),
        effect: ConfigEffect::Loosens,
    });
    let cell = Cell {
        id: CellId::parse(CELL).unwrap(),
        institution: INSTITUTION.to_owned(),
        environment: "test".to_owned(),
    };
    for (signer, seed) in SIGNERS {
        let message = content.message(&cell, signer, Instant::parse(AT).unwrap());
        let signature = hex(pair(seed).sign(&message).as_ref());
        run(
            db,
            &format!(
                "INSERT INTO config.approval (release_id, change_id, digest, signer, key_id, signature, signed_at) SELECT id, change_id, config.digest(id), '{signer}', 'key1', '\\x{signature}', '{AT}' FROM config.release"
            ),
        );
    }
    for state in ["approved", "scheduled", "active"] {
        run(
            db,
            &format!("UPDATE config.release SET state = '{state}', effective_at = now()"),
        );
    }
}

/// One release of risk rules without a rule, urgent, so that it needs no silent run, with
/// the signatures of two staff persons.
pub(crate) fn risk_release(db: &TestDb) {
    let empty = |signer: &str| risk::Signature {
        staff: signer.to_owned(),
        bytes: Vec::new(),
    };
    let release = risk::Release {
        version: 1,
        rules: "[]".to_owned(),
        mandatory: "[]".to_owned(),
        author: AUTHOR.to_owned(),
        signatures: [empty(SIGNERS[0].0), empty(SIGNERS[1].0)],
        basis: risk::Basis::Urgent("test".to_owned()),
    };
    let message = release.digest();
    let [one, two] = SIGNERS.map(|(_, seed)| hex(pair(seed).sign(&message).as_ref()));
    let content = hex(aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, b"[]").as_ref());
    run(
        db,
        &format!(
            "INSERT INTO risk.release (version, content_hash, rules, mandatory, author, first_signer, first_signature, second_signer, second_signature, basis, reason) VALUES (1, '{content}', '[]', '[]', '{AUTHOR}', '{}', '\\x{one}', '{}', '\\x{two}', 'urgent', 'test')",
            SIGNERS[0].0, SIGNERS[1].0
        ),
    );
}
