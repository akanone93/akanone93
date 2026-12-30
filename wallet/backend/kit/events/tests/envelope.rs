// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The envelope: what is written is read again, and everything else is refused.
#![allow(clippy::unwrap_used, reason = "tests may stop")]

use kit_events::{Envelope, Value};
use proptest::prelude::*;

const SAMPLE: &str = include_str!("../../../../registers/samples/ledger/holdExpired.json");

fn read(value: &Value) -> Result<Envelope, &'static str> {
    Envelope::read(value.to_string().as_bytes()).map_err(|refused| refused.field)
}

fn sample() -> Value {
    serde_json::from_str(SAMPLE).unwrap()
}

fn set(envelope: &mut Value, field: &str, value: &str) {
    let fields = envelope.as_object_mut().unwrap();
    fields.insert(field.to_owned(), value.into());
}

// Verifies: ARC-070.
#[test]
fn an_envelope_is_written_as_it_was_read() {
    let envelope = read(&sample()).unwrap();
    assert_eq!(envelope.kind(), "ledger.holdExpired.v1");
    assert_eq!(envelope.source(), "ledger");
    assert_eq!(envelope.sequence(), 1);
    let again: Value = serde_json::from_str(&envelope.to_json()).unwrap();
    let mut expected = sample();
    // The span is the one of the event itself.
    let trace = "00-0af7651916cd43dd8448eb211c80319c-8000000000000002-01";
    set(&mut expected, "traceparent", trace);
    assert_eq!(again, expected);
    assert_eq!(read(&again), Ok(envelope.clone()));
    assert!(!format!("{envelope:?}").contains("XAF"), "no data in a log");
}

// Verifies: ARC-070, ARC-076.
#[test]
fn an_envelope_with_a_wrong_field_is_refused() {
    let wrong = [
        ("specversion", "0.3"),
        ("id", "mov_01m8qedc00e008000000000002"),
        ("type", "ledger.holdExpired"),
        ("type", "ledger.holdExpired.v0"),
        ("type", "ledger.holdExpired.v1.v1"),
        ("type", "ledger.v1"),
        ("source", "ledger"),
        ("source", "mov_01m8qedc00e008000000000001/ledger"),
        ("source", "cel_01m8qedc00e008000000000001/ledger/other"),
        ("source", "cel_01m8qedc00e008000000000001/"),
        ("subject", "Ada Lovelace"),
        ("subject", "hld_01M8QEDC00E008000000000001"),
        ("subject", "Ada:7"),
        ("subject", "xaf:2026-12-01"),
        ("subject", "+12025550147"),
        ("subject", "2025550147"),
        ("time", "2026-12-01"),
        ("sequence", "0"),
        ("sequence", "-1"),
        ("sequence", "+1"),
        ("sequence", "99999999999999999999"),
        ("cause", "evt_01m8qedc00e008000000000002"),
        (
            "traceparent",
            "00-00000000000000000000000000000000-b7ad6b7169203331-01",
        ),
        (
            "traceparent",
            "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331",
        ),
        ("data", "text"),
    ];
    for (field, value) in wrong {
        let mut changed = sample();
        set(&mut changed, field, value);
        assert_eq!(read(&changed), Err(field), "{field}: {value}");
        changed.as_object_mut().unwrap().remove(field);
        assert!(read(&changed).is_err(), "without {field}");
    }
    let mut more = sample();
    set(&mut more, "order", "pay");
    assert_eq!(read(&more), Err("unknown"));
    let long = format!("{}{}", SAMPLE, " ".repeat(131_072));
    assert!(Envelope::read(long.as_bytes()).is_err());
}

// Verifies: ARC-070.
#[test]
fn a_subject_has_one_of_the_known_forms() {
    for subject in [
        "hld_01m8qedc00e008000000000001",
        "00000000-0000-4000-8000-000000000021",
        "2026-12-01",
        "XAF:2026-12-01",
        "block:7",
    ] {
        let mut changed = sample();
        set(&mut changed, "subject", subject);
        assert_eq!(read(&changed).unwrap().subject(), subject);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    // Verifies: ARC-076.
    #[test]
    fn a_damaged_envelope_is_refused_or_reads_the_same_again(
        place in 0_usize..SAMPLE.len(), byte in any::<u8>(),
    ) {
        let mut bytes = SAMPLE.as_bytes().to_vec();
        if let Some(target) = bytes.get_mut(place) {
            *target = byte;
        }
        if let Ok(envelope) = Envelope::read(&bytes) {
            prop_assert_eq!(Envelope::read(envelope.to_json().as_bytes()), Ok(envelope));
        }
    }
}
