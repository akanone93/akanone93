// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the reader of a content refuses.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{Channel, Content, Refusal, Word as _, content};
use support::confirm::{APPROVAL, QUOTE, UNTIL, binding, payment};

fn read(text: &str) -> Option<Refusal> {
    Content::read(text.as_bytes()).err()
}

// Verifies: PRF-019. No subject and no document is declared, so none is accepted.
#[test]
fn what_is_not_declared_is_refused() {
    assert!(proofs::Subject::read("daily_limit").is_err());
    assert!(proofs::Document::read("terms").is_err());
    let row = r#"{"key":"subject","type":"code","value":"daily_limit"},{"key":"new_value","type":"code","value":"wide"}"#;
    let text = format!(
        r#"{{"act":"change","ref":"{APPROVAL}","rows":[{row}],"until":"{UNTIL}","v":"1"}}"#
    );
    assert_eq!(read(&text), Some(Refusal::Content));
}

// Verifies: PRF-003, PRF-019.
// Example: PRF-003/a.
// Example: PRF-019/a.
#[test]
fn the_reader_refuses_every_other_form() {
    let right = content(&payment(), &binding(QUOTE), Channel::App)
        .and_then(|content| content.write())
        .unwrap();
    let inside = right.trim_start_matches('{').trim_end_matches('}');
    let (first, rest) = inside.split_once(',').unwrap();
    assert_eq!(read(&format!("{{{rest},{first}}}")), Some(Refusal::Form));
    let amount = r#"{"key":"amount","type":"amount","value":"500.00 ETB"},"#;
    let check = r#"{"key":"name_check","type":"code","value":"confirmed"},"#;
    let form = [
        (":", ": "),
        (
            r#""key":"amount","type":"amount""#,
            r#""type":"amount","key":"amount""#,
        ),
        (r#""value":"Abebe Bikila""#, r#""value":"""#),
        (r#""rows":["#, r#""rows":[[],"#),
        (r#""rows":["#, r#""rows":[],"rows":["#),
    ];
    let content = [
        ("500.00 ETB", "1,250.00 ETB"),
        ("500.00 ETB", "500.0 ETB"),
        ("payment_send", "payment_gift"),
        (r#""type":"phone""#, r#""type":"account""#),
        (r#""type":"name""#, r#""type":"text""#),
        (r#""type":"amount""#, r#""type":"sum""#),
        (r#""key":"to_name""#, r#""key":"title""#),
        ("\"confirmed\"", "\"right\""),
        (amount, ""),
        (
            r#""key":"name_check""#,
            r#""key":"name_check","label":"Name""#,
        ),
        (r#""v":"1""#, r#""v":"2""#),
        (r#","v":"1""#, r#","v":"1","z":"1""#),
        (r#""act":"#, r#""a":"title","act":"#),
        ("qte_", "lac_"),
        (r#","until""#, r#","rows_":"x","until""#),
        ("Abebe Bikila", r"Abebe\nBikila"),
        ("Abebe Bikila", "Abebe \u{202e}Bikila"),
        ("Abebe Bikila", "Abe\u{301}be"),
    ];
    for (changes, refusal) in [(&form[..], Refusal::Form), (&content[..], Refusal::Content)] {
        for (one, other) in changes {
            let changed = right.replacen(one, other, 1);
            assert_ne!(changed, right, "{one}");
            assert_eq!(read(&changed), Some(refusal), "{one} to {other}");
        }
    }
    let doubled = right.replacen(check, &check.repeat(2), 1);
    assert_eq!(read(&doubled), Some(Refusal::Content));
    let total = r#",{"key":"total","type":"amount","value":"505.00 ETB"}"#;
    assert_eq!(read(&right.replacen(total, "", 1)), Some(Refusal::Content));
    let long = right.replacen("Abebe", &"A".repeat(8192), 1);
    assert_eq!(read(&long), Some(Refusal::Size));
    let nested = r#"{"rows":[{"rows":[]}]}"#;
    assert_eq!(read(nested), Some(Refusal::Form));
}
