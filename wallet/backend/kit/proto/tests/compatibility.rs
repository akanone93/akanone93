// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A change by addition keeps old and new clients working; a removal is found.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[allow(
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::indexing_slicing,
    missing_docs,
    unreachable_pub,
    reason = "generated code"
)]
#[rustfmt::skip]
#[path = "gen/before/messages/mod.rs"]
mod before;

#[allow(
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::indexing_slicing,
    missing_docs,
    unreachable_pub,
    reason = "generated code"
)]
#[rustfmt::skip]
#[path = "gen/after/messages/mod.rs"]
mod after;

use std::path::Path;

use buffa::{EnumValue, Message};

use after::sample::v1::{Kind as NewKind, Note as NewNote};
use before::sample::v1::{Kind as OldKind, Note as OldNote};

fn new_note() -> NewNote {
    NewNote {
        text: "a".to_owned(),
        minor_units: 5,
        kind: EnumValue::from(NewKind::KIND_URGENT),
        added: "b".to_owned(),
        ..Default::default()
    }
}

// Verifies: ARC-034, ARC-035.
#[test]
fn an_old_client_reads_a_new_binary_message() {
    let old = OldNote::decode_from_slice(&new_note().encode_to_vec()).unwrap();
    assert_eq!((old.text.as_str(), old.minor_units), ("a", 5));
    assert_eq!(old.kind.to_i32(), 2);
}

// Verifies: ARC-035.
#[test]
fn an_old_client_reads_new_json_with_a_field_it_does_not_know() {
    let json = r#"{"text":"a","minorUnits":"5","kind":"KIND_PLAIN","added":"b"}"#;
    let old: OldNote = serde_json::from_str(json).unwrap();
    assert_eq!((old.text.as_str(), old.minor_units), ("a", 5));
    assert_eq!(old.kind, EnumValue::from(OldKind::KIND_PLAIN));
}

/// A new value of an enumeration is not an addition that JSON clients survive:
/// an old reader refuses the whole message by its name.
// Verifies: ARC-035.
#[test]
fn an_old_client_refuses_new_json_with_an_enum_value_it_does_not_know() {
    let json = serde_json::to_string(&new_note()).unwrap();
    assert!(serde_json::from_str::<OldNote>(&json).is_err());
}

// Verifies: ARC-035.
#[test]
fn a_new_client_reads_an_old_message() {
    let old = OldNote {
        text: "a".to_owned(),
        minor_units: 5,
        ..Default::default()
    };
    let binary = NewNote::decode_from_slice(&old.encode_to_vec()).unwrap();
    let json: NewNote = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
    for new in [binary, json] {
        assert_eq!((new.text.as_str(), new.minor_units), ("a", 5));
        assert_eq!(new.added, "");
    }
}

/// Runs the check of `wallet/proto/buf.yaml` on two sample folders.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the test runs the program of the developer's machine that checks the interfaces"
)]
fn breaking(changed: &str) -> (bool, String) {
    let testdata = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let buf = std::env::var_os("BUF").unwrap_or_else(|| "buf".into());
    let output = std::process::Command::new(buf)
        .current_dir(testdata)
        .args(["breaking", changed, "--against", "compat-before"])
        .output()
        .expect("buf is installed");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.success(), text)
}

// Verifies: ARC-034.
#[test]
fn the_check_accepts_an_addition_and_finds_a_removal() {
    assert!(breaking("compat-after").0);
    let (accepted, report) = breaking("breaking-removed");
    assert!(!accepted);
    assert!(
        report.contains("minor_units") || report.contains("\"2\""),
        "{report}"
    );
}
