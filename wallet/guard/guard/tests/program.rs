// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `wallet-guard` as it is delivered, asked over TLS.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    unreachable_pub,
    dead_code,
    reason = "a failed step stops the test; shared helpers"
)]

#[path = "../src/tests/database.rs"]
mod database;
#[path = "../../door/tests/support/pki.rs"]
mod pki;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use proofs::{Algorithm, Word as _};
use wallet_door::Files;
use wallet_door::json::to_base64;
use wallet_guard::MIGRATIONS;

use pki::{Pki, Program, private};

const CELL: &str = "cel_01jv0000000000000000000000";
const REPORT: &str = "/wallet.v1.GuardService/ReportPinSet";

fn name(part: &str) -> String {
    format!("spiffe://{CELL}.test/{part}")
}

fn pair() -> (Vec<u8>, String) {
    let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
    let file = EcdsaKeyPair::generate_pkcs8(algorithm, &SystemRandom::new()).unwrap();
    let key = EcdsaKeyPair::from_pkcs8(algorithm, file.as_ref()).unwrap();
    let public = to_base64(key.public_key().as_ref());
    (file.as_ref().to_vec(), public)
}

fn settings(db: &database::Db, pki: &Pki) -> String {
    let file = |name: &str, bytes: &[u8]| private(&pki.folder.join(name), bytes);
    file("signing", &pair().0);
    file("hash", &[7; 32]);
    file("seal", &[9; 32]);
    let alg = Algorithm::Es256.write();
    let mut text = format!(
        "cell {CELL}\nenv test\nmode native\n\
         institution ins_01jv0000000000000000000001\n\
         database host=127.0.0.1 port={} user=wallet_guard dbname={}\n\
         signing_key guard-1 signing\nhash_key hash\nseal_key seal\nday_begins_ms 0\n\
         portal https://portal.test\nconsole https://console.test\nrelying_party test\n",
        db.port, db.name,
    );
    for (line, kid) in [
        ("engine_key", "engine-1"),
        ("cover_key", "watch-1"),
        ("pin_key", "pin-1"),
        ("custodian_key", "custodian-1"),
    ] {
        let public = pair().1;
        text = [text, format!("{line} {kid} {alg} {public}\n")].concat();
    }
    text
}

fn report(set_at: &str) -> String {
    format!(
        "{{\"partyId\":\"pty_01jv0000000000000000000001\",\"setAt\":\"{set_at}\",\
         \"pinWay\":\"recovered\"}}"
    )
}

// Verifies: GRD-042, GRD-051, ARC-093.
#[tokio::test]
async fn the_program_admits_each_part_for_its_operations_and_keeps_a_report_once() {
    let db = database::Db::new().await;
    let pki = Pki::new();
    let settings = settings(&db, &pki);
    let start = || {
        let binary = env!("CARGO_BIN_EXE_wallet-guard");
        Program::start(binary, &settings, &pki, &name("guard"))
    };
    let (first, second) = (start(), start());
    let pin = pki.part(&name("pin"));
    let now = u64::try_from(pki::now_seconds()).unwrap() * 1000;
    let body = report(&proofs::Instant::from_millis(now).unwrap().write());

    // No part of the table, an ended certificate, a part of another cell.
    let ended = Files::new(pki.issue(&name("pin"), -1800, -60)).unwrap();
    let foreign = pki.part("spiffe://cel_01jv0000000000000000000009.test/pin");
    for files in [&pki.part(&name("parties")), &ended, &foreign] {
        assert_eq!(first.ask(files, REPORT, None, body.clone()).await, None);
    }
    // A part of the table, for an operation that is not its own.
    let engine = pki.part(&name("engine"));
    let answer = first.ask(&engine, REPORT, None, body.clone()).await;
    let (status, text) = answer.unwrap();
    assert_eq!(status, 403, "{text}");
    assert!(text.contains("WLT-0005"), "{text}");
    let permit = "/wallet.v1.GuardService/RequestPermit";
    let answer = first.ask(&pin, permit, None, "{}".to_owned()).await;
    assert_eq!(answer.unwrap().0, 403);

    let entries = "SELECT count(*) FROM guard.journal";
    let before = db.count(entries).await;
    let (one, other) = tokio::join!(
        first.ask(&pin, REPORT, None, body.clone()),
        second.ask(&pin, REPORT, None, body.clone())
    );
    let (one, other) = (one.unwrap(), other.unwrap());
    assert_eq!((one.0, other.0), (200, 200), "{one:?} {other:?}");
    let entered = db.count(entries).await;
    assert_eq!(entered, before + 1);
    // Stopped hard and started again: the same report changes nothing.
    drop((first, second));
    let third = start();
    let again = third.ask(&pin, REPORT, None, body).await.unwrap();
    assert_eq!(again.0, 200, "{}", again.1);
    assert_eq!(db.count(entries).await, entered);
}
