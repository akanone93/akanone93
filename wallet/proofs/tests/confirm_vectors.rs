// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The vectors in `vectors/` about confirmations, permits and staff, in the form that
//! `vectors.rs` describes.
//!
//! * `contents.json`: `text` is a content, or is refused as one.
//! * `values.json`: `value` is the one form of a value of this `type`, or is refused.
//! * `destinations.json`: `to` is a destination in its machine form, `label` the word of the
//!   register beside it, `type` and `value` the row `to_account`.
//! * `evidence.json`: evidence for the content `payment with charges`. `signature_hex` is made over
//!   `signed_bytes_hex`, `sh` is their hash, and `thumbprint` names the public key (RFC 7638). The
//!   receiver is the cell of `statements.json`, knows `test-only-p256` as phone key and
//!   `test-only-other-p256` as approval key of the person, has approved the release
//!   `sha256:release-7` in `en` and `am`, and knows the key `test-only-ed25519` of the PIN
//!   service. Without `signature_hex` the evidence is from USSD.
//! * `permits.json`: a request with its instruction and permit, both made with
//!   `test-only-ed25519`.
//! * `staff.json`: `text` is a content that staff sign; `challenge` belongs to it and the nonce,
//!   and `values` is what each member says.
//!
//! `cargo test --test write_confirm_vectors -- --ignored` writes the files anew.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    ActCode, CellId, Channel, Checked, Closed as _, CodePurpose, Content, Destination, Effect,
    Evidence, Hash, Instruction, Method, NameCheck, Object, Payee, Payment, Permit, Permitted,
    PinProof, RowKey, RowType, RowValue, SignedBytes, StaffContent, StaffKind, Statement, Value,
    Word as _, content,
};
use support::confirm::{QUOTE, binding, payment};
use support::evidence::Receiver;
use support::files::{hex, joined, optional, outcome, read, text};
use support::meaning::Meaning as _;
use support::permitted::Transfer;
use support::{CELL, ED25519, Judged, Register, expected, unhex, w};

/// Acts whose subjects and documents nobody has declared yet, so no content of them is right.
const UNDECLARED: [ActCode; 2] = [ActCode::Document, ActCode::Change];

// Verifies: PRF-002, PRF-003, PRF-019. Every act and every code stands in a good line.
#[test]
fn content_vectors_pass() {
    let (mut good, mut bad) = (0, 0);
    let (mut acts, mut texts) = (Vec::new(), Vec::new());
    for mut row in read("contents.json") {
        let (name, expect) = (text(&mut row, "name"), text(&mut row, "expect"));
        let bytes = text(&mut row, "text");
        row.finish().unwrap();
        let read = Content::read(bytes.as_bytes());
        assert_eq!(outcome(read.as_ref().err().copied()), expect, "{name}");
        if let Ok(content) = read {
            assert_eq!(content.write().unwrap(), bytes, "{name}");
            acts.push(content.act());
            texts.push(bytes);
            good += 1;
        } else {
            bad += 1;
        }
    }
    assert_eq!((good, bad), (83, 43));
    for act in ActCode::ALL.iter().filter(|act| !UNDECLARED.contains(act)) {
        assert!(acts.contains(act), "{}", act.write());
    }
    let says = |key: &str, code: String| {
        let row = format!(r#""key":"{key}","type":"code","value":"{code}""#);
        assert!(texts.iter().any(|text| text.contains(&row)), "{row}");
    };
    for check in NameCheck::ALL {
        says("name_check", check.write());
    }
    for purpose in CodePurpose::ALL {
        says("purpose", purpose.write());
    }
}

// Verifies: PRF-002, PRF-019.
#[test]
fn value_vectors_pass() {
    let (mut good, mut bad) = (0, 0);
    for mut row in read("values.json") {
        let kind: RowType = w(&text(&mut row, "type"));
        let (value, expect) = (text(&mut row, "value"), text(&mut row, "expect"));
        row.finish().unwrap();
        let read = RowValue::read(kind, &value);
        assert_eq!(outcome(read.as_ref().err().copied()), expect, "{value}");
        assert!(read.is_err() || read.is_ok_and(|read| read.write() == value));
        if expect == "ok" {
            good += 1;
        } else {
            bad += 1;
        }
    }
    assert_eq!((good, bad), (63, 148));
}

// Verifies: PRF-002, PRF-019.
#[test]
fn destination_vectors_pass() {
    for mut row in read("destinations.json") {
        let to: Destination = w(&text(&mut row, "to"));
        let refund = matches!(to, Destination::Origin(_));
        let label = optional(&mut row, "label").map(|label| w(&label));
        let mut facts = Payment {
            payee: Payee::new(to, label).unwrap(),
            ..payment()
        };
        if refund {
            facts.movement = w("refund");
        }
        let content = content(&facts, &binding(QUOTE), Channel::App).unwrap();
        let shown = content.row(RowKey::ToAccount).unwrap();
        assert_eq!(shown.kind().write(), text(&mut row, "type"));
        assert_eq!(shown.write(), text(&mut row, "value"));
        row.finish().unwrap();
    }
}

/// Checks a statement of the test key of the other parts.
fn checked<T: Judged>(statement: String, cell: &CellId) -> Statement<Checked<T>> {
    let (text, keys) = (Statement::received(statement), ED25519.keys::<T>());
    T::judge(text, None, &expected(cell), &keys, Register::First).unwrap()
}

fn judge(row: &mut Object, receiver: &Receiver, content: &str, shown: &str) -> String {
    let device = w(&text(row, "device"));
    let pin = joined(row, "pin_proof").map(|pin| checked::<PinProof>(pin, &receiver.cell));
    let signature = optional(row, "signature_hex").map(|digits| {
        let key: Hash = w(&text(row, "thumbprint"));
        let signature: [u8; 64] = unhex(&digits).try_into().unwrap();
        (key, signature)
    });
    let method = match (text(row, "method").as_str(), &signature, &pin) {
        ("signature", Some((key, signature)), None) => Method::Signature {
            key: *key,
            signature,
        },
        ("pin", Some((key, signature)), Some(proof)) => Method::Pin {
            key: *key,
            signature,
            proof,
        },
        ("pin", None, Some(proof)) => Method::UssdPin { proof },
        _ => panic!("a method without its parts"),
    };
    let evidence = Evidence {
        content: content.as_bytes(),
        shown: shown.as_bytes(),
        challenge: w(&text(row, "challenge")),
        device: &device,
        method,
    };
    let verified = evidence.verify(payment(), &binding(QUOTE), &receiver.known());
    outcome(verified.err())
}

// Verifies: PRF-002, PRF-004, PRF-015, PRF-018, PRF-020.
#[test]
fn evidence_vectors_pass() {
    let mut count = 0;
    for mut row in read("evidence.json") {
        let name = text(&mut row, "name");
        let (content, shown) = (text(&mut row, "content"), text(&mut row, "shown"));
        let cell: CellId = w(&text(&mut row, "cell_of_signer"));
        let signed = SignedBytes::new(&cell, content.as_bytes(), shown.as_bytes());
        assert_eq!(hex(signed.as_bytes()), text(&mut row, "signed_bytes_hex"));
        assert_eq!(signed.hash().write(), text(&mut row, "sh"), "{name}");
        let mut receiver = Receiver::new();
        receiver.now = w(&text(&mut row, "now"));
        let expect = text(&mut row, "expect");
        let judged = judge(&mut row, &receiver, &content, &shown);
        assert_eq!(judged, expect, "{name}");
        row.finish().unwrap();
        count += 1;
    }
    assert_eq!(count, 13);
}

// Verifies: PRF-002, PRF-009.
#[test]
fn permit_vectors_pass() {
    let cell = w(CELL);
    for mut row in read("permits.json") {
        let mut take = |name| text(&mut row, name);
        let (name, expect, now) = (take("name"), take("expect"), take("now"));
        let request = Transfer {
            connector: Some(w(&take("connector"))),
            op: Some(w(&take("op"))),
            request_key: w(&take("request_key")),
            amount: w(&take("amount")),
            currency: w(&take("currency")),
            to: w(&take("to")),
        };
        let instruction = joined(&mut row, "instruction").unwrap();
        let permit = joined(&mut row, "permit").unwrap();
        row.finish().unwrap();
        let instruction = checked::<Instruction>(instruction, &cell);
        let permit = checked::<Permit>(permit, &cell);
        let permitted = Permitted::check(request, instruction, permit, w(&now));
        assert_eq!(outcome(permitted.err()), expect, "{name}");
    }
}

// Verifies: PRF-002, PRF-008.
#[test]
fn staff_vectors_pass() {
    let (mut good, mut bad, mut said) = (0, 0, Vec::new());
    for mut row in read("staff.json") {
        let (name, expect) = (text(&mut row, "name"), text(&mut row, "expect"));
        let bytes = text(&mut row, "text");
        let read = StaffContent::read(bytes.as_bytes());
        assert_eq!(outcome(read.as_ref().err().copied()), expect, "{name}");
        if let Ok(content) = read {
            let nonce: [u8; 32] = unhex(&text(&mut row, "nonce_hex")).try_into().unwrap();
            let challenge = content.challenge(&nonce).unwrap().write();
            assert_eq!(challenge, text(&mut row, "challenge"), "{name}");
            assert_eq!(content.write().unwrap(), bytes, "{name}");
            let values = row.take("values");
            let Some(Value::List(values)) = values else {
                panic!("{name}: a good line without its values")
            };
            assert_eq!(content.meaning(), values, "{name}");
            said.extend(values);
            good += 1;
        } else {
            bad += 1;
        }
        row.finish().unwrap();
    }
    assert_eq!((good, bad), (10, 6));
    for kind in StaffKind::ALL {
        assert!(said.contains(&format!("kind={}", kind.write())));
    }
    for effect in Effect::ALL {
        assert!(said.contains(&format!("effect={}", effect.write())));
    }
}
