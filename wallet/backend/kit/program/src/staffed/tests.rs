// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    reason = "a failed step stops the test; the shapes are known and small"
)]

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::SystemRandom as Entropy;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_db::RowId;
use kit_request::{from_base64, to_base64url};
use proofs::{Effect, Hash, StaffContent, StaffKind, Word as _};
use serde_json::{Value, json};

use std::collections::BTreeSet;

use super::check::ADMINISTERS;
use super::check::{Site, dashed};
use super::{ACCESS_RIGHTS, Book, Change, Right, Trust, changes, version_of};

const NOW: u64 = 1_800_000_000_000;
const HOUR: u64 = 3_600_000;
const PORTAL: &str = "https://ops.wallet.example";
const CONSOLE: &str = "https://safety.wallet.example";

/// The base64 of the interface: padded, in the alphabet with `+` and `/`.
fn base64(bytes: &[u8]) -> String {
    let mut text = to_base64url(bytes).replace('-', "+").replace('_', "/");
    while !text.len().is_multiple_of(4) {
        text.push('=');
    }
    text
}

struct Person {
    row: RowId,
    pair: EcdsaKeyPair,
    credential: Vec<u8>,
}

fn person(n: u8) -> Person {
    let mut bytes = [0; 16];
    (bytes[6], bytes[8], bytes[15]) = (0x70, 0x80, n);
    Person {
        row: RowId::new(bytes),
        pair: EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap(),
        credential: vec![n; 8],
    }
}

fn stf(row: RowId) -> String {
    let id = kit_ids::StaffId::from_bytes(*row.as_bytes());
    id.unwrap().to_string()
}

fn content(rights: &str, subject: RowId, begun: u64) -> String {
    let text = format!(
        "[\"assignment\", \"{}\", \"viewer\", [\"{rights}\"], [], [], null, null, \
         \"2027-01-01\", \"2027-03-01\"]",
        dashed(subject.as_bytes()).unwrap()
    );
    let reference = dashed(&digest(&SHA256, text.as_bytes()).as_ref()[..16]).unwrap();
    let content = StaffContent {
        kind: StaffKind::read("access").unwrap(),
        op: proofs::Word::read("staff.AssignRole").unwrap(),
        reference: proofs::Word::read(&reference).unwrap(),
        digest: Hash::of(text.as_bytes()),
        effect: Effect::read("loosens").unwrap(),
        amount: None,
        currency: None,
        to: None,
        not_before: proofs::Instant::from_millis(begun).unwrap(),
        expires: proofs::Instant::from_millis(begun + HOUR).unwrap(),
    };
    content.write().unwrap()
}

fn signature(by: &Person, content: &str, origin: &str, nonce: u8) -> Value {
    let nonce = [nonce; 32];
    let challenge = StaffContent::read(content.as_bytes())
        .unwrap()
        .challenge(&nonce)
        .unwrap();
    let client = format!(
        r#"{{"type":"webauthn.get","challenge":"{}","origin":"{origin}","crossOrigin":false}}"#,
        to_base64url(challenge.as_bytes())
    );
    let mut data = digest(&SHA256, b"wallet.example").as_ref().to_vec();
    data.extend_from_slice(&[0x05, 0, 0, 0, 1]);
    let signed = [data.as_slice(), digest(&SHA256, client.as_bytes()).as_ref()].concat();
    let signature = by.pair.sign(&Entropy::new(), &signed).unwrap();
    json!({
        "credentialId": base64(&by.credential), "nonce": base64(&nonce),
        "authenticatorData": base64(&data), "clientDataJson": base64(client.as_bytes()),
        "signature": base64(signature.as_ref()),
    })
}

fn entry(subject: RowId, right: &str, content: &str, signatures: &[Value]) -> Value {
    json!({
        "assignment": {
            "id": "00000000-0000-7000-8000-0000000000b1", "personId": stf(subject),
            "roleCode": "viewer", "scope": {}, "from": "2027-01-01", "until": "2027-03-01",
        },
        "rights": [right],
        "content": base64(content.as_bytes()),
        "signatures": signatures,
    })
}

fn world() -> (Book, Trust, [Person; 3]) {
    let people = [person(1), person(2), person(3)];
    let mut book = Book::default();
    for (n, one) in people.iter().enumerate() {
        let public = one.pair.public_key().as_ref().to_vec();
        book.keys.insert(one.credential.clone(), (one.row, public));
        if n < 2 {
            let right = Right {
                person: one.row,
                rights: vec!["wallet.staff.rights".to_owned()],
                ended: false,
                counts: true,
                begun: true,
                over: false,
            };
            book.rights.insert(one.row, right);
        }
    }
    let trust = Trust {
        site: Site {
            relying_party: "wallet.example".to_owned(),
            portal: PORTAL.to_owned(),
            console: CONSOLE.to_owned(),
        },
        ..Trust::default()
    };
    (book, trust, people)
}

fn added(book: &Book, trust: &Trust, entry: &Value, keys: &[Value]) -> bool {
    let answer = json!({ "version": "1", "keys": keys, "assignments": [entry] });
    let found = changes(book, trust, &answer, NOW);
    found.iter().any(|change| matches!(change, Change::Add(_)))
}

// Verifies: STF-020, STF-021, PRF-008.
// Example: STF-020/a.
#[test]
fn an_entry_counts_only_with_two_administrators_over_exactly_its_content() {
    let (book, trust, [a, b, c]) = world();
    let subject = c.row;
    let right = "wallet.config.view";
    let text = content(right, subject, NOW - 25 * HOUR);
    let one = signature(&a, &text, PORTAL, 1);
    let two = signature(&b, &text, CONSOLE, 2);
    let good = entry(subject, right, &text, &[one.clone(), two.clone()]);
    assert!(added(&book, &trust, &good, &[]));
    let refused = |signatures: &[Value]| {
        assert!(!added(
            &book,
            &trust,
            &entry(subject, right, &text, signatures),
            &[]
        ));
    };
    // One signature, none, three, the same person twice, both on the portal.
    refused(std::slice::from_ref(&two));
    refused(&[]);
    refused(&[one.clone(), two.clone(), one.clone()]);
    refused(&[one.clone(), signature(&a, &text, CONSOLE, 2)]);
    refused(&[one.clone(), signature(&b, &text, PORTAL, 2)]);
    // One nonce twice, a foreign origin, the subject as a signer.
    refused(&[one.clone(), signature(&b, &text, CONSOLE, 1)]);
    refused(&[one.clone(), signature(&b, &text, "https://evil.example", 2)]);
    refused(&[one.clone(), signature(&c, &text, CONSOLE, 2)]);
    // A changed role under the old signatures.
    let changed = entry(
        subject,
        "wallet.config.approve",
        &text,
        &[one.clone(), two.clone()],
    );
    assert!(!added(&book, &trust, &changed, &[]));
    // The wait has not passed.
    let early = content(right, subject, NOW - 23 * HOUR);
    let signatures = [
        signature(&a, &early, PORTAL, 1),
        signature(&b, &early, CONSOLE, 2),
    ];
    let early = entry(subject, right, &early, &signatures);
    assert!(!added(&book, &trust, &early, &[]));
    // The key of a signer has ended.
    let public = b.pair.public_key().as_ref();
    let ended = json!({
        "personId": stf(b.row), "credentialId": base64(&b.credential),
        "publicKey": base64(public), "ended": true,
    });
    assert!(!added(&book, &trust, &good, &[ended]));
    assert!(from_base64("a-b").is_none());
}

// Verifies: STF-021, STF-020.
#[test]
fn an_end_acts_without_a_signature_and_nothing_goes_back() {
    let (mut book, trust, [a, _, c]) = world();
    let gone = json!({ "assignment": {
        "id": dashed(a.row.as_bytes()).unwrap(), "personId": stf(a.row), "roleCode": "x",
        "from": "2027-01-01", "until": "2027-03-01", "ended": true,
    } });
    let answer = json!({ "version": "2", "assignments": [gone] });
    let found = changes(&book, &trust, &answer, NOW);
    assert!(matches!(found.as_slice(), [Change::Narrow(one)] if one.ended));
    // An administrator whose right ends in this answer signs nothing that comes with it.
    let text = content("wallet.config.view", c.row, NOW - 25 * HOUR);
    let signatures = [
        signature(&a, &text, PORTAL, 1),
        signature(&c, &text, CONSOLE, 2),
    ];
    let new = entry(c.row, "wallet.config.view", &text, &signatures);
    assert!(!added(&book, &trust, &new, &[]));
    // An ended assignment does not return.
    book.rights.get_mut(&a.row).unwrap().ended = true;
    assert!(changes(&book, &trust, &answer, NOW).is_empty());
    assert_eq!(version_of(&answer, 2), Some(2));
    assert_eq!(version_of(&answer, 3), None);
}

/// The book of a new cell: the keys of the ceremony and nothing else.
fn ceremony() -> (Book, Trust, [Person; 5]) {
    let (_, trust, _) = world();
    let people = [person(1), person(2), person(3), person(4), person(5)];
    let mut book = Book::default();
    for one in &people[..4] {
        let public = one.pair.public_key().as_ref().to_vec();
        book.keys.insert(one.credential.clone(), (one.row, public));
    }
    (book, trust, people)
}

fn holds(book: &mut Book, id: u8, person: RowId, ended: bool) {
    let right = Right {
        person,
        rights: ACCESS_RIGHTS.map(str::to_owned).to_vec(),
        ended,
        counts: !ended,
        begun: true,
        over: false,
    };
    book.rights.insert(RowId::new([id; 16]), right);
}

// Verifies: STF-060, STF-061, STF-020.
#[test]
fn the_persons_of_the_ceremony_administer_until_two_persons_have_held_the_right() {
    let (mut book, trust, [a, b, c, d, stranger]) = ceremony();
    let two = BTreeSet::from(ACCESS_RIGHTS);
    for one in [&a, &b, &c, &d] {
        assert_eq!(book.permissions(one.row), two);
    }
    assert!(book.permissions(stranger.row).is_empty());
    assert!(!book.stands_in(a.row, "wallet.config.approve", &book.keys));
    // Two of them sign; one alone, the subject and a stranger do not count.
    let right = ADMINISTERS;
    let text = content(right, c.row, NOW - 25 * HOUR);
    let signed = |second: &Person| {
        let signatures = [
            signature(&a, &text, PORTAL, 1),
            signature(second, &text, CONSOLE, 2),
        ];
        entry(c.row, right, &text, &signatures)
    };
    assert!(added(&book, &trust, &signed(&b), &[]));
    assert!(!added(&book, &trust, &signed(&c), &[]));
    assert!(!added(&book, &trust, &signed(&stranger), &[]));
    let alone = entry(c.row, right, &text, &[signature(&a, &text, CONSOLE, 1)]);
    assert!(!added(&book, &trust, &alone, &[]));
    // One holder: the others still stand in. Whoever has lost the right does not.
    holds(&mut book, 1, c.row, false);
    assert_eq!(book.permissions(a.row), two);
    assert!(added(&book, &trust, &signed(&b), &[]));
    holds(&mut book, 1, c.row, true);
    assert!(book.permissions(c.row).is_empty());
    assert_eq!(book.permissions(a.row), two);
    // A second holder: nobody of the ceremony stands in, although one assignment has ended.
    holds(&mut book, 2, stranger.row, false);
    for one in [&a, &b, &c, &d] {
        assert!(book.permissions(one.row).is_empty());
    }
    assert!(!added(&book, &trust, &signed(&b), &[]));
    assert_eq!(book.permissions(stranger.row), two);
}
