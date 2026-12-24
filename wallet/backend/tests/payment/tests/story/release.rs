// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first release of the configuration: an institution, signed by two persons with keys
//! made here. Signing has no operation in this story; the rows are written as `staff` would.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use configuration::ConfigEffect;
use configuration::sign::{Cell, Content, KeyList, Trust};
use kit_ids::{CellId, ConfigVersionId, Instant};
use kit_testdb::TestDb;

use crate::pinside::CELL;
use crate::world::hex;

const AT: &str = "2026-01-01T00:00:00.000Z";
const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
const INSTITUTION: &str = "ins_00000000000000000000000001";
const AUTHOR: &str = "stf_00000000000000000000000009";
const ID: &str = "00000000-0000-7000-8000-000000000001";
const SIGNERS: [(u8, &str); 2] = [
    (1, "stf_00000000000000000000000001"),
    (2, "stf_00000000000000000000000002"),
];

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

fn cell() -> Cell {
    Cell {
        id: CellId::parse(CELL).unwrap(),
        institution: INSTITUTION.to_owned(),
        environment: "test".to_owned(),
    }
}

/// The keys that the program trusts.
pub(crate) fn trust() -> Arc<dyn Trust> {
    let keys = SIGNERS.map(|(seed, signer)| {
        let public = pair(seed).public_key().as_ref().to_vec();
        ((signer.to_owned(), "key1".to_owned()), public)
    });
    Arc::new(KeyList {
        cell: cell(),
        keys: BTreeMap::from(keys),
        release_line: pair(99).public_key().as_ref().to_vec(),
        loosen_wait: Duration::ZERO,
    })
}

fn run(db: &TestDb, statement: &str) {
    db.psql("postgres", &["BEGIN", CAUSE, statement, "COMMIT"])
        .unwrap();
}

fn sign_row(db: &TestDb, seed: u8, signer: &str) {
    let found = db.ask(&format!(
        "SELECT encode(uuid_send(id), 'hex') || ' ' || encode(config.digest(id), 'hex') \
         FROM config.release WHERE id = '{ID}'"
    ));
    let (id, digest) = found.trim().split_once(' ').unwrap();
    let id = u128::from_str_radix(id, 16).unwrap().to_be_bytes();
    let content = Content {
        release: ConfigVersionId::from_bytes(id).unwrap().to_string(),
        digest: digest.to_owned(),
        not_before: Instant::parse(AT).unwrap(),
        effect: ConfigEffect::Loosens,
    };
    let signed_at = Instant::parse(AT).unwrap();
    let signature = pair(seed).sign(&content.message(&cell(), signer, signed_at));
    let bytes = hex(signature.as_ref());
    run(
        db,
        &format!(
            "INSERT INTO config.approval (release_id, change_id, digest, signer, key_id, \
             signature, signed_at) SELECT id, change_id, config.digest(id), '{signer}', 'key1', \
             '\\x{bytes}', '{AT}' FROM config.release WHERE id = '{ID}'"
        ),
    );
}

/// The release, approved by two persons and active.
pub(crate) fn activate(db: &TestDb) {
    let institution = r#"{"legalName":"A","languages":["en"]}"#;
    run(
        db,
        &format!(
            "INSERT INTO config.cell (institution, environment) VALUES ('{INSTITUTION}', 'test')"
        ),
    );
    run(
        db,
        &format!(
            "INSERT INTO config.release (id, title, reason, created_by) \
             VALUES ('{ID}', 'first', 'r', '{AUTHOR}')"
        ),
    );
    run(
        db,
        &format!(
            "INSERT INTO config.document_version (id, release_id, kind, name, schema_version, \
             content, created_by, reason) VALUES (gen_random_uuid(), '{ID}', 'institution', \
             'default', 1, convert_to('{institution}', 'UTF8'), '{AUTHOR}', 'r')"
        ),
    );
    run(
        db,
        &format!("UPDATE config.release SET state = 'checked' WHERE id = '{ID}'"),
    );
    run(
        db,
        &format!(
            "UPDATE config.release SET effect = 'loosens', change_id = uuidv7(), \
             not_before = '{AT}' WHERE id = '{ID}'"
        ),
    );
    for (seed, signer) in SIGNERS {
        sign_row(db, seed, signer);
    }
    for state in ["approved", "scheduled", "active"] {
        run(
            db,
            &format!(
                "UPDATE config.release SET state = '{state}', effective_at = now() \
                 WHERE id = '{ID}'"
            ),
        );
    }
}
