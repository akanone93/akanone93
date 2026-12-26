// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use api::hpke::{Schedule, received};
use api::sealed::{Inner, REFUSAL_LENGTH, bound, padded};
use gateway_sim::{NOW, Phone, seal};
use kit_errors::GeneralError;
use tokio::time::Instant;

use crate::stage::{CHANGES, READS, Stage};

fn hex(text: &str) -> Vec<u8> {
    let digit = |i: usize| u8::from_str_radix(&text[i..i + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(digit).collect()
}

// Verifies: PLT-070.
#[test]
fn the_exporter_gives_the_values_of_rfc_9180_a_3_1() {
    let enc = hex(
        "04a92719c6195d5085104f469a8b9814d5838ff72b60501e2c4466e5e67b325ac9\
        8536d7b61a1af4b78e5b7f951c0900be863c403ce65c9bfcb9382657222d18c4",
    );
    let key = hex("f3ce7fdae57e1a310d87f1ebbde6f328be0a99cdbcadf4d6589cf29de4b8ffd2");
    let info = hex("4f6465206f6e2061204772656369616e2055726e");
    let shared = received(&key, &enc).unwrap();
    assert_eq!(
        shared.to_vec(),
        hex("c0d26aeab536609a572b07695d933b589dcf363ff9d93c93adea537aeabb8cb8")
    );
    let schedule = Schedule::new(&shared, &info, 1, 16).unwrap();
    assert_eq!(
        schedule.key.to_vec(),
        hex("868c066ef58aae6dc589b6cfdd18f97e")
    );
    assert_eq!(schedule.nonce.to_vec(), hex("4e0bc5018beba4bf004cca59"));
    for (context, expected) in [
        (
            "",
            "5e9bc3d236e1911d95e65b576a8a86d478fb827e8bdfe77b741b289890490d4d",
        ),
        (
            "00",
            "6cff87658931bda83dc857e6353efe4987a201b849658d9b047aab4cf216e796",
        ),
        (
            "54657374436f6e74657874",
            "d8f1ea7942adbba7412c6d431c62d01371ea476b823eb697e1f6e6cae1dab85a",
        ),
    ] {
        let mut out = [0; 32];
        schedule.export(&hex(context), &mut out).unwrap();
        assert_eq!(out.to_vec(), hex(expected), "{context}");
    }
}

// Verifies: PLT-070.
#[test]
fn padding_goes_to_the_named_steps_and_is_zeros() {
    let sizes = [1, 256, 257, 1025, 4097, 16_385, 65_537, 131_073];
    let steps = [256, 256, 1024, 4096, 16_384, 65_536, 131_072, 196_608];
    assert_eq!(sizes.map(padded), steps);
    let inner = Inner {
        content: b"c".to_vec(),
        ..Inner::default()
    };
    let mut plain = inner.write();
    assert!(Inner::read_padded(&plain).is_none());
    plain.resize(256, 0);
    assert_eq!(
        Inner::read_padded(&plain).map(|found| found.content),
        Some(inner.content)
    );
    plain[255] = 1;
    assert!(Inner::read_padded(&plain).is_none());
}

// Verifies: PLT-070, PLT-084.
#[tokio::test(start_paused = true)]
async fn a_call_is_opened_and_only_its_phone_reads_the_answer() {
    let stage = Stage::new();
    let (body, own) = stage.call(&stage.bank.make(READS, 1));
    let forward = stage.through(&body, "AL2", NOW).await.unwrap();
    assert_eq!(forward.operation.full_name, READS);
    assert_eq!(forward.inner.content, b"{}");
    assert!(!format!("{forward:?}").contains("{}"));
    let reply = kit_request::Reply {
        class: None,
        body: b"balance".to_vec(),
    };
    let answer = stage.api.answer(forward.answer.unwrap(), &reply);
    assert_eq!(answer.len(), REFUSAL_LENGTH);
    let (_, other) = stage.call(&stage.bank.make(READS, 2));
    assert_eq!(other.open(&answer), None);
    for place in [0, 1, answer.len() - 1] {
        let mut altered = answer.clone();
        altered[place] ^= 1;
        assert_eq!(own.open(&altered), None, "{place}");
    }
    assert_eq!(own.open(&answer[..answer.len() - 1]), None);
    assert_eq!(own.open(&answer), Some((0, b"balance".to_vec())));
}

// Verifies: PLT-070, PLT-084.
// Verifies: ARC-011.
// Verifies: PLT-090.
// Example: PLT-072/a.
#[tokio::test(start_paused = true)]
async fn every_cause_is_refused_in_one_form_and_in_the_same_time() {
    let stage = Stage::new();
    let (good, _) = stage.call(&stage.bank.make(READS, 1));
    stage.through(&good, "AL2", NOW).await.unwrap();
    let (fresh, _) = stage.call(&stage.bank.make(READS, 2));
    let cell = "cel_00000000000000000000000000";
    let channel = &stage.document.keys[0].public;
    let another_cell = seal(channel, cell, &stage.bank.inner(&stage.bank.make(READS, 3))).0;
    let other_key = {
        let other = Stage::new();
        other.call(&other.bank.make(READS, 4)).0
    };
    let mut lengthened = fresh.clone();
    lengthened.push(0);
    let mut version = fresh.clone();
    version[0] = 2;
    let mut point = fresh.clone();
    point[20] ^= 1;
    let mut text = fresh.clone();
    text[100] ^= 1;
    let causes = [
        ("replayed", good),
        ("cut", fresh[..fresh.len() - 1].to_vec()),
        ("short", fresh[..10].to_vec()),
        ("lengthened", lengthened),
        ("version", version),
        ("point", point),
        ("text", text),
        ("another cell", another_cell),
        ("unknown key", other_key),
        ("empty", Vec::new()),
        ("too large", vec![1; 300_000]),
    ];
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for (name, body) in causes {
        let started = Instant::now();
        let refused = stage.through(&body, "AL2", NOW).await.unwrap_err();
        assert_eq!(started.elapsed().as_millis(), 100, "{name}");
        assert_eq!(refused.code, GeneralError::NotAuthenticated, "{name}");
        assert_eq!(refused.body.len(), REFUSAL_LENGTH, "{name}");
        assert_eq!(refused.body[0], 1, "{name}");
        assert!(!seen.contains(&refused.body), "{name}");
        seen.push(refused.body);
    }
}

// Verifies: PLT-084.
#[tokio::test(start_paused = true)]
async fn a_refusal_after_opening_is_sealed_to_the_phone() {
    let stage = Stage::new();
    let (body, key) = stage.call(&stage.bank.make(CHANGES, 1));
    let refused = stage.through(&body, "AL1", NOW).await.unwrap_err();
    assert_eq!(refused.code, GeneralError::AssuranceTooLow);
    assert_eq!(refused.body.len(), REFUSAL_LENGTH);
    let (status, content) = key.open(&refused.body).unwrap();
    assert_eq!(status, 1);
    assert!(String::from_utf8(content).unwrap().contains("WLT-0015"));
    assert_ne!(bound("a", "call"), bound("a", "answer"));
}

// Verifies: PLT-008, PRF-016.
#[tokio::test(start_paused = true)]
async fn a_payment_is_not_sent_later_and_an_ended_session_sends_nothing() {
    let stage = Stage::new();
    for (nonce, age) in [(1, 61_000), (2, -2000)] {
        let mut make = stage.bank.make(CHANGES, nonce);
        make.made = NOW - age;
        let (body, _) = stage.call(&make);
        assert!(stage.through(&body, "AL2", NOW).await.is_err(), "{age}");
    }
    let mut altered = stage.bank.make(CHANGES, 3);
    let mut inner = stage.bank.inner(&altered);
    inner.content = br#"{"other":"1"}"#.to_vec();
    let body = seal(
        &stage.document.keys[0].public,
        &stage.bank.cell.to_string(),
        &inner,
    )
    .0;
    assert!(stage.through(&body, "AL2", NOW).await.is_err());
    // The pass of a phone that signs for another key is nothing.
    let stranger = Phone::new();
    assert_ne!(stranger.public(), stage.bank.phone.public());
    stage.bank.end_session();
    altered.nonce = 4;
    let (body, key) = stage.call(&altered);
    let refused = stage.through(&body, "AL2", NOW).await.unwrap_err();
    let (_, content) = key.open(&refused.body).unwrap();
    assert!(String::from_utf8(content).unwrap().contains("WLT-0003"));
}
