// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `wallet-pin` as it is delivered, asked over TLS.

use std::process::{Command, Stdio};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use proofs::Word;
use wallet_door::Files;
use wallet_door::json::{Value, to_base64};
use wallet_pin::{CheckPin, Entry, Maker, PartKey, SetPin};

use crate::parts::Phone;
use crate::pki::{Pki, Program, now_seconds, private};
use crate::world::{CELL, World, party};

const SERVICE: &str = "/wallet.v1.PinService/";

fn name(part: &str) -> String {
    format!("spiffe://{CELL}.test/{part}")
}

fn line(key: &str, part: &PartKey) -> String {
    let (kid, alg) = (part.kid.write(), part.alg.write());
    format!("{key} {kid} {alg} {}\n", to_base64(&part.public))
}

/// The settings that fit the keys and the database of the world.
fn settings(world: &World, pki: &Pki) -> String {
    let file = |name: &str, bytes: &[u8]| {
        private(&pki.folder.join(name), bytes);
        name.to_owned()
    };
    let envelope = file("envelope", &world.keys.envelope_secret());
    let verifier = file("verifier", &[5; 32]);
    let random = SystemRandom::new();
    let proof = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random);
    let proof = file("proof", proof.unwrap().as_ref());
    std::fs::write(pki.folder.join("public"), b"envelope key 1").unwrap();
    let millis = u64::try_from(now_seconds()).unwrap() * 1000;
    let at = |millis: u64| proofs::Instant::from_millis(millis).unwrap().write();
    let (from, until) = (at(millis - 86_400_000), at(millis + 86_400_000));
    let mut text = format!(
        "cell {CELL}\nenv test\nguard {}\n\
         database host=127.0.0.1 port={} user=wallet_pin dbname={}\n\
         envelope_key pin-envelope-1 {envelope} {from} {until} public\n\
         verifier_key pin-verifier-1 {verifier}\nproof_key pin-proof-1 {proof}\n\
         reader identity\nreader guard\nportal https://portal.example portal.example\n\
         console https://console.example console.example\ncomparisons 4\n",
        crate::pki::free(),
        world.db.port,
        world.db.name,
    );
    text += &line("gateway_key", &world.gateway.part_key());
    text += &line("watch_key", &world.watch.part_key());
    for custodian in &world.custodians {
        text += &line("custodian_key", &custodian.part_key());
    }
    text
}

fn start(text: &str, pki: &Pki) -> Program {
    Program::start(env!("CARGO_BIN_EXE_wallet-pin"), text, pki, &name("pin"))
}

fn text(bytes: &[u8]) -> Value {
    Value::text(to_base64(bytes))
}

fn maker(maker: &Maker) -> Value {
    let Maker::Phone { device, phone_key } = maker else {
        panic!("a phone")
    };
    let phone = Value::object([
        ("device_id", Value::text(device.write())),
        ("phone_key", Value::text(phone_key.write())),
    ]);
    Value::object([("phone", phone)])
}

fn envelope(entry: &Entry) -> Value {
    Value::object([
        ("envelope", text(&entry.envelope)),
        ("content", text(&entry.content)),
        ("shown", text(&entry.shown)),
    ])
}

fn set(call: &SetPin) -> String {
    let entries = Value::object([
        ("first", envelope(&call.first)),
        ("second", envelope(&call.second)),
        ("first_maker", maker(&call.first.maker)),
        ("second_maker", maker(&call.second.maker)),
    ]);
    let party = Value::text(call.party.write());
    Value::object([("party_id", party), ("entries", entries)]).write()
}

fn check(call: &CheckPin, purpose: &str) -> String {
    Value::object([
        ("party_id", Value::text(call.party.write())),
        ("purpose", Value::text(purpose)),
        ("maker", maker(&call.entry.maker)),
        ("envelope", envelope(&call.entry)),
    ])
    .write()
}

fn key(n: u32) -> String {
    format!("00000000-0000-4000-9000-{n:012}")
}

async fn ask(
    program: &Program,
    files: &Files,
    operation: &str,
    n: u32,
    body: String,
) -> (u16, String) {
    let path = format!("{SERVICE}{operation}");
    let answer = program.ask(files, &path, Some(&key(n)), body).await;
    answer.expect("no answer")
}

/// A new check of this PIN, made at this moment.
async fn typed(world: &World, phone: &Phone, pin: &str) -> String {
    world
        .clock
        .set(u64::try_from(now_seconds()).unwrap() * 1000);
    let call = world.check(&party(1), phone, pin).await;
    check(&call, "PIN_PURPOSE_SIGN_IN")
}

// Verifies: ARC-093, IDN-115.
#[tokio::test]
async fn the_program_admits_identity_alone_and_keeps_the_count_over_a_hard_stop() {
    let world = World::at(u64::try_from(now_seconds()).unwrap() * 1000).await;
    let pki = Pki::new();
    let settings = settings(&world, &pki);
    let program = start(&settings, &pki);
    let identity = pki.part(&name("identity"));
    let state = format!("{{\"partyId\":\"{}\"}}", party(1).write());
    let path = format!("{SERVICE}GetState");

    // Another part, a certificate that has ended or lives too long, and another cell.
    let ended = Files::new(pki.issue(&name("identity"), -1800, -60)).unwrap();
    let long = Files::new(pki.issue(&name("identity"), -60, 7200)).unwrap();
    let foreign = pki.part("spiffe://cel_01jv0000000000000000000009.test/identity");
    for files in [&pki.part(&name("engine")), &ended, &long, &foreign] {
        let answer = program.ask(files, &path, None, state.clone()).await;
        assert_eq!(answer, None);
    }
    assert_eq!(anonymous(&program), "");
    let (status, _) = ask(&program, &identity, "GetState", 1, state.clone()).await;
    assert_eq!(status, 200);
    // What a message does not define is refused.
    let more = state.replace('}', ",\"more\":1}");
    assert_eq!(ask(&program, &identity, "GetState", 1, more).await.0, 400);

    let phone = Phone::new(1);
    let reference = world.registration();
    let person = party(1);
    let new = world.new_pin(
        &person,
        &phone,
        ("739214", "739214"),
        (None, true),
        &reference,
    );
    let (status, answer) = ask(&program, &identity, "SetPin", 2, set(&new.await)).await;
    assert_eq!(status, 200, "{answer}");

    // The same envelope: once with its key, and bound to no other act.
    let right = typed(&world, &phone, "739214").await;
    let (status, first) = ask(&program, &identity, "CheckPin", 3, right.clone()).await;
    assert_eq!(status, 200, "{first}");
    let again = ask(&program, &identity, "CheckPin", 3, right.clone()).await;
    assert_eq!(again, (200, first));
    let repeated = ask(&program, &identity, "CheckPin", 4, right.clone()).await;
    assert!(repeated.1.contains("WLT-1356"), "{repeated:?}");
    let right = typed(&world, &phone, "739214").await;
    let other = right.replace("PIN_PURPOSE_SIGN_IN", "PIN_PURPOSE_APPROVE");
    let other = ask(&program, &identity, "CheckPin", 5, other).await;
    assert!(other.1.contains("WLT-1356"), "{other:?}");

    // Five wrong PINs, asked of two instances; the waiting times are passed by hand.
    let second = start(&settings, &pki);
    for n in 0..5 {
        let instance = if n % 2 == 0 { &program } else { &second };
        let wrong = typed(&world, &phone, "582937").await;
        let (status, answer) = ask(instance, &identity, "CheckPin", 10 + n, wrong).await;
        assert_eq!(status, 400, "{answer}");
        assert!(answer.contains("WLT-13"), "{answer}");
        world
            .db
            .run(
                "SET session_replication_role = replica; \
                 UPDATE pin.verifier SET wait_until = last_try_at + interval '1 microsecond' \
                 WHERE wait_until IS NOT NULL; SET session_replication_role = origin",
            )
            .await;
    }
    assert_eq!(world.tries(&party(1)).await, 5);
    drop((program, second));
    let program = start(&settings, &pki);
    let right = typed(&world, &phone, "739214").await;
    let (status, answer) = ask(&program, &identity, "CheckPin", 20, right).await;
    assert_eq!(status, 400);
    assert!(answer.contains("WLT-1353 PIN_LOCKED"), "{answer}");
    world.assert_no_pin();
}

/// What a caller without any certificate gets to see of an answer.
fn anonymous(program: &Program) -> String {
    let mut child = Command::new("openssl")
        .args(["s_client", "-quiet", "-tls1_3", "-connect"])
        .arg(program.address.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::io::Write::write_all(
        child.stdin.as_mut().unwrap(),
        b"POST /wallet.v1.PinService/GetState HTTP/1.1\r\nhost: x\r\ncontent-length: 2\r\n\r\n{}",
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}
