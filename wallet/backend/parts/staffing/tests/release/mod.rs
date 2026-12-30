// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One active release of the configuration, signed by two staff persons, without which
//! `staff-configuration` does not serve. As in the test of that program.

use std::fmt::Write as _;

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use configuration::ConfigEffect;
use configuration::sign::{Cell, Content, Subject};
use kit_ids::{CellId, ConfigVersionId, Instant};
use kit_testdb::TestDb;

use super::{CELL, INSTITUTION, hex};

const CONFIG_CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
const AUTHOR: &str = "stf_01m8qedc00e008000000000019";
const SIGNERS: [(&str, u8); 2] = [
    ("stf_01m8qedc00e008000000000011", 11),
    ("stf_01m8qedc00e008000000000012", 12),
];
const AT: &str = "2026-01-01T00:00:00.000Z";
pub(crate) const PACK: &str = include_str!("../../../../../countries/xt/pack.json");

/// The signature of the release line over a pack.
pub(crate) fn signed_pack() -> String {
    hex(pair(7).sign(PACK.as_bytes()).as_ref())
}

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

fn run(db: &TestDb, statements: &str) {
    db.psql("postgres", &["BEGIN", CONFIG_CAUSE, statements, "COMMIT"])
        .unwrap();
}
/// The lines of the file `trust` of the program.
pub(crate) fn trust() -> String {
    let mut trust = format!(
        "release-line {}\nloosen-wait 60\n",
        hex(pair(7).public_key().as_ref())
    );
    for (signer, seed) in SIGNERS {
        let key = hex(pair(seed).public_key().as_ref());
        writeln!(trust, "staff {signer} key1 {key}").unwrap();
    }
    trust
}

/// One active release, signed by two staff persons.
pub(crate) fn seed(db: &TestDb) {
    let release = "00000000-0000-7000-8000-000000000001";
    run(db, "SELECT kit.set_record_limit('config', 1000, 2000)");
    let institution =
        r#"{"legalName":"A","languages":["en"],"values":{"limits.level1.dayMax":40000}}"#;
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
    run(
        db,
        &format!(
            "INSERT INTO config.document_version (id, release_id, kind, name, schema_version, content, created_by, reason) VALUES (uuidv7(), '{release}', 'institution', 'default', 1, convert_to('{institution}', 'UTF8'), '{AUTHOR}', 'r')"
        ),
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
