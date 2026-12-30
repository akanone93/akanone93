// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the reader of a content refuses.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{Content, Refusal, Word as _};
use support::confirm::{APPROVAL, UNTIL};
use support::wrong::wrong_contents;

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
    let wrong = wrong_contents();
    assert!(wrong.len() >= 30);
    for (name, refusal, text) in wrong {
        assert_eq!(read(&text), Some(refusal), "{name}");
    }
}
