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
use core::fmt::Write as _;
use kit_contract::{
    Access, Approval, Caller, Effect as Effect_, Operation, PLAIN_MEMBERS, SIGNING, SIGNING_ALONE,
    STOPPING, StaffSigned,
};
use kit_db::RowId;
use kit_request::Home;
use kit_request::{from_base64, to_base64url};
use proofs::{Effect, Hash, StaffContent, StaffKind, Word as _};
use serde_json::{Value, json};

use std::collections::BTreeSet;

use super::check::ADMINISTERS;
use super::check::{Site, dashed};
use super::{
    ACCESS_RIGHTS, Asks, Book, Change, LIST_AGE_MS, Place, Right, SignedChange, Signers,
    StaffRights, Term, Trust, alone, changes, classes, places, version_of,
};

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
                term: Term::Begun,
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
        term: Term::Begun,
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

/// What staff sign for an operation: this content, from `begun` on for an hour.
fn act(op: &str, complete: &[u8], begun: u64) -> String {
    let content = StaffContent {
        kind: StaffKind::read("access").unwrap(),
        op: proofs::Word::read(op).unwrap(),
        reference: proofs::Word::read("ref-1").unwrap(),
        digest: Hash::of(complete),
        effect: Effect::read("loosens").unwrap(),
        amount: None,
        currency: None,
        to: None,
        not_before: proofs::Instant::from_millis(begun).unwrap(),
        expires: proofs::Instant::from_millis(begun + 48 * HOUR).unwrap(),
    };
    content.write().unwrap()
}

fn beside(by: &Person, content: &str, origin: &str, nonce: u8) -> StaffSigned {
    let value = signature(by, content, origin, nonce);
    let bytes = |name: &str| from_base64(value[name].as_str().unwrap()).unwrap();
    StaffSigned {
        content: content.as_bytes().to_vec(),
        digest: *StaffContent::read(content.as_bytes())
            .unwrap()
            .digest
            .as_bytes(),
        nonce: bytes("nonce").try_into().unwrap(),
        credential: bytes("credentialId"),
        authenticator_data: bytes("authenticatorData"),
        client_data_json: bytes("clientDataJson"),
        signature: bytes("signature"),
    }
}

const REQUEST: &[u8] = br#"{"recoveryId":"rec_1","allow":true}"#;
const SIGNED: &str = r#"{"allow":"true","recoveryId":"rec_1"}"#;

const BY_STAFF: &[Access] = &[Access::new(Caller::Staff, &[Approval::FourEyes])];

const fn staffed(name: &'static str, permissions: &'static [&'static str]) -> Operation {
    Operation {
        name: "Op",
        full_name: name,
        effect: Effect_::Acts,
        access: BY_STAFF,
        permissions,
        feature: "",
        assurance: kit_contract::Assurance::Al0,
        steps: &[],
        acts: &[],
        confirmation: "",
        part: "",
        takes_id: false,
    }
}

const PREPARES: &str = "wallet.test.prepare";
const APPROVES: &str = "wallet.merchant.approve";
/// Class S2, approved with a right of its own.
static NAME: Operation = staffed("merchant.ApproveName", &[PREPARES, APPROVES]);
/// Class S3.
static RESUME: Operation = staffed("connector.Resume", &[PREPARES, "wallet.connector.approve"]);
/// Class S1.
static REPLACE: Operation = staffed("card.Replace", &[PREPARES]);
static APPROVE: Operation = staffed("ops.ApproveAction", &[PREPARES]);
static REVIEW: Operation = staffed("ops.ReturnItem", &[PREPARES]);

/// The rights of a program whose lists give the first person `PREPARES` and the second all.
fn rights(book: Book, as_of: u64) -> StaffRights {
    let home = Home {
        cell: kit_ids::CellId::parse("cel_01jv000000e00800000000000a").unwrap(),
        env: proofs::Env::Test,
        part: kit_request::Part::home(kit_contract::Module::Staff).unwrap(),
    };
    let rights = StaffRights::new(home, std::path::Path::new("/nowhere"));
    let (_, trust, _) = world();
    *rights.held.lock().unwrap() = std::sync::Arc::new(Book {
        site: trust.site,
        as_of: Some(as_of),
        ..book
    });
    rights
}

fn signers_world() -> (Book, [Person; 3]) {
    let (mut book, _, people) = world();
    for (n, one) in people.iter().enumerate() {
        let all = [PREPARES, APPROVES, "wallet.connector.approve"];
        let held = all.iter().take(if n == 1 { 3 } else { 1 });
        let right = Right {
            person: one.row,
            rights: held.map(|right| (*right).to_owned()).collect(),
            ended: false,
            counts: true,
            term: Term::Begun,
        };
        book.rights.insert(one.row, right);
    }
    (book, people)
}

fn who(person: &Person) -> kit_ids::StaffId {
    kit_ids::StaffId::from_bytes(*person.row.as_bytes()).unwrap()
}

// Verifies: STF-030, STF-031, STF-032, STF-033, PRF-008.
#[test]
fn two_persons_count_only_for_exactly_this_request_with_their_rights() {
    let (book, [maker, checker, third]) = signers_world();
    let rights = rights(book, NOW);
    let begun = NOW - HOUR;
    let ask = |operation: &'static Operation, by: &Person, signed: &[StaffSigned], request, now| {
        rights.signers(&Asks {
            who: who(by),
            operation,
            request,
            signed,
            now,
        })
    };
    let name = act("merchant.ApproveName", SIGNED.as_bytes(), begun);
    let of = |by, content: &str, origin, nonce| beside(by, content, origin, nonce);
    let good = [of(&maker, &name, PORTAL, 1), of(&checker, &name, PORTAL, 2)];
    let two = |person: &Person| Signers::Two(who(person));
    assert_eq!(ask(&NAME, &checker, &good, REQUEST, NOW), two(&maker));
    assert_eq!(ask(&NAME, &maker, &good, REQUEST, NOW), two(&checker));
    // Somebody else, another byte, another operation, another time.
    let nobody = Signers::Nobody;
    assert_eq!(ask(&NAME, &third, &good, REQUEST, NOW), nobody);
    let other = br#"{"recoveryId":"rec_2","allow":true}"#;
    assert_eq!(ask(&NAME, &checker, &good, other, NOW), nobody);
    assert_eq!(ask(&NAME, &checker, &good, b"{", NOW), nobody);
    assert_eq!(ask(&RESUME, &checker, &good, REQUEST, NOW), nobody);
    assert_eq!(ask(&NAME, &checker, &good, REQUEST, begun - 1), nobody);
    let over = begun + 48 * HOUR;
    assert_eq!(ask(&NAME, &checker, &good, REQUEST, over), nobody);
    // One alone, one person twice, and the two in the wrong order: the one who prepares may not
    // approve.
    assert_eq!(ask(&NAME, &maker, &good[..1], REQUEST, NOW), nobody);
    let twice = [of(&maker, &name, PORTAL, 1), of(&maker, &name, PORTAL, 2)];
    assert_eq!(ask(&NAME, &maker, &twice, REQUEST, NOW), nobody);
    let turned = [good[1].clone(), good[0].clone()];
    assert_eq!(ask(&NAME, &checker, &turned, REQUEST, NOW), nobody);
    let weak = [of(&maker, &name, PORTAL, 1), of(&third, &name, PORTAL, 2)];
    assert_eq!(ask(&NAME, &maker, &weak, REQUEST, NOW), nobody);
    // A signature of another content, of a broken key and from another page.
    let less = act("merchant.ApproveName", b"less", begun);
    let mixed = [good[0].clone(), of(&checker, &less, PORTAL, 2)];
    assert_eq!(ask(&NAME, &maker, &mixed, REQUEST, NOW), nobody);
    let mut broken = good.clone();
    broken[1].signature[9] ^= 1;
    assert_eq!(ask(&NAME, &maker, &broken, REQUEST, NOW), nobody);
    let phished = "https://ops.wallet.example.evil";
    let false_page = [good[0].clone(), of(&checker, &name, phished, 2)];
    assert_eq!(ask(&NAME, &maker, &false_page, REQUEST, NOW), nobody);
}

// Verifies: STF-025, STF-033, STF-036.
#[test]
fn the_second_look_is_at_the_console_and_old_lists_give_nobody() {
    let (book, [maker, checker, _]) = signers_world();
    let content = act("connector.Resume", SIGNED.as_bytes(), NOW);
    let rights = rights(book, NOW);
    let ask = |signed: &[StaffSigned], now| {
        rights.signers(&Asks {
            who: who(&checker),
            operation: &RESUME,
            request: REQUEST,
            signed,
            now,
        })
    };
    let first = beside(&maker, &content, PORTAL, 1);
    let portal = [first.clone(), beside(&checker, &content, PORTAL, 2)];
    assert_eq!(ask(&portal, NOW), Signers::Nobody);
    let console = [first, beside(&checker, &content, CONSOLE, 2)];
    assert_eq!(ask(&console, NOW), Signers::Two(who(&maker)));
    // The console of the one who prepares is no second look.
    let wrong = [
        beside(&maker, &content, CONSOLE, 1),
        beside(&checker, &content, PORTAL, 2),
    ];
    assert_eq!(ask(&wrong, NOW), Signers::Nobody);
    assert_ne!(ask(&console, NOW + LIST_AGE_MS), Signers::Nobody);
    assert_eq!(ask(&console, NOW + LIST_AGE_MS + 1), Signers::Nobody);
}

// Verifies: STF-030, STF-034, OPS-031.
#[test]
fn one_person_signs_the_class_of_one_and_operations_hands_a_change_on() {
    let (book, [maker, checker, _]) = signers_world();
    let rights = rights(book, NOW);
    let ask = |operation: &'static Operation, by: &Person, signed: &[StaffSigned]| {
        rights.signers(&Asks {
            who: who(by),
            operation,
            request: REQUEST,
            signed,
            now: NOW,
        })
    };
    let replace = act("card.Replace", SIGNED.as_bytes(), NOW);
    let own = [beside(&maker, &replace, PORTAL, 1)];
    assert_eq!(ask(&REPLACE, &maker, &own), Signers::Alone);
    assert_eq!(ask(&REPLACE, &checker, &own), Signers::Nobody);
    // The signed operation is another one: here only the persons are told.
    let name = act("merchant.ApproveName", b"whatever the module has kept", NOW);
    let both = [
        beside(&maker, &name, PORTAL, 1),
        beside(&checker, &name, PORTAL, 2),
    ];
    let maker_is = Signers::Two(who(&maker));
    assert_eq!(ask(&APPROVE, &checker, &both), maker_is);
    assert_eq!(ask(&REVIEW, &checker, &both), Signers::Nobody);
    assert_eq!(ask(&NAME, &checker, &both), Signers::Nobody);
    // What loosens waits a day from its preparation, whoever has signed.
    for (age, holds) in [(24 * HOUR - 1, false), (24 * HOUR, true)] {
        let fees = act("pricing.EnterRate", b"rate", NOW - age);
        let both = [
            beside(&maker, &fees, PORTAL, 1),
            beside(&checker, &fees, CONSOLE, 2),
        ];
        let found = ask(&APPROVE, &checker, &both);
        assert_eq!(found == maker_is, holds, "{age}");
    }
}

// Verifies: STF-027, STF-030. Every action of `operations` has the class of the document.
#[test]
fn an_operation_without_a_class_is_never_signed() {
    assert_eq!(classes("connector.Resume").map(|(low, ..)| low), Some(3));
    assert!(classes("party.Get").is_none() && !alone("party.Get"));
    assert!(alone("movement.Cancel") && alone("risk.DecideCase"));
    let sorted = |all: Vec<&str>| all.is_sorted() && !all.is_empty();
    assert!(sorted(SIGNING.iter().map(|row| row.0).collect()));
    assert!(sorted(SIGNING_ALONE.to_vec()) && sorted(STOPPING.to_vec()));
    assert!(sorted(PLAIN_MEMBERS.iter().map(|row| row.0).collect()));
}

/// The answer of `staff.GetChange` about a change of `merchant.ApproveName`.
fn kept(maker: &Person, begun: u64, signatures: &[(&Person, &str, u8)]) -> Value {
    let time = |millis: u64| proofs::Instant::from_millis(millis).unwrap().write();
    let members = StaffContent {
        reference: proofs::Word::read("mer_1").unwrap(),
        kind: StaffKind::read("resolution").unwrap(),
        ..StaffContent::read(act("merchant.ApproveName", SIGNED.as_bytes(), begun).as_bytes())
            .unwrap()
    };
    let text = members.write().unwrap();
    let given: Vec<Value> = signatures
        .iter()
        .map(|(by, origin, nonce)| {
            let page = if *origin == "CONSOLE" {
                CONSOLE
            } else {
                PORTAL
            };
            json!({
                "personId": stf(by.row),
                "origin": format!("STAFF_SIGNATURE_ORIGIN_{origin}"),
                "evidence": signature(by, &text, page, *nonce),
            })
        })
        .collect();
    let mut hex = String::new();
    for byte in digest(&SHA256, SIGNED.as_bytes()).as_ref() {
        write!(hex, "{byte:02x}").unwrap();
    }
    json!({ "change": {
        "kind": "STAFF_CHANGE_KIND_RESOLUTION", "op": "merchant.ApproveName", "ref": "mer_1",
        "digest": hex, "content": base64(SIGNED.as_bytes()),
        "effect": "STAFF_CHANGE_EFFECT_LOOSENS", "preparedBy": stf(maker.row),
        "preparedAt": time(begun), "expiresAt": time(begun + 48 * HOUR),
        "signatures": given, "state": "STAFF_CHANGE_STATE_APPROVED",
    } })
}

// Verifies: STF-030, STF-033, PRF-008. What `staff` keeps reaches the door of the module that
// acts with the very bytes that both persons have signed.
#[test]
fn a_change_as_staff_answers_it_passes_the_door_that_acts() {
    let (book, [maker, checker, third]) = signers_world();
    let rights = rights(book, NOW);
    let begun = NOW - HOUR;
    let both = [
        (&third, "PORTAL", 3),
        (&checker, "CONSOLE", 2),
        (&maker, "PORTAL", 1),
    ];
    let change = SignedChange::read(&kept(&maker, begun, &both)).unwrap();
    assert!(change.approved);
    assert_eq!(change.content, SIGNED.as_bytes());
    assert_eq!(
        (&*change.operation, &*change.reference, &*change.prepared_by),
        ("merchant.ApproveName", "mer_1", &*stf(maker.row))
    );
    let now = kit_ids::Instant::from_unix_millis(i64::try_from(NOW).unwrap()).unwrap();
    let signed = kit_request::staff_signatures(&change.signatures, &NAME, now).unwrap();
    let asks = |who, request| Asks {
        who,
        operation: &NAME,
        request,
        signed: &signed,
        now: NOW,
    };
    let found = rights.signers(&asks(who(&checker), REQUEST));
    assert_eq!(found, Signers::Two(who(&maker)));
    let other = br#"{"recoveryId":"rec_2","allow":true}"#;
    assert_eq!(rights.signers(&asks(who(&checker), other)), Signers::Nobody);

    // Members that do not fit together, and one without a signature that approves.
    let whole = kept(&maker, begun, &both);
    for (name, value) in [
        ("content", json!(base64(b"{}"))),
        ("digest", json!("00")),
        ("op", json!("")),
        ("preparedAt", json!("yesterday")),
        ("signatures", json!([{ "personId": stf(maker.row) }])),
    ] {
        let mut broken = whole.clone();
        broken["change"][name] = value;
        assert!(SignedChange::read(&broken).is_none(), "{name}");
    }
    let alone = SignedChange::read(&kept(&maker, begun, &both[2..])).unwrap();
    assert!(!alone.signatures.contains(','));
    let mut waiting = kept(&maker, begun, &[]);
    waiting["change"]["state"] = json!("STAFF_CHANGE_STATE_WAITING");
    let waiting = SignedChange::read(&waiting).unwrap();
    assert!(!waiting.approved && waiting.signatures.is_empty());
}

// Verifies: STF-020, OPS-018.
#[test]
fn the_place_of_a_person_is_known_only_from_assignments_that_count() {
    let (mut book, _, [_, _, one]) = world();
    let id = RowId::new([0, 0, 0, 0, 0, 0, 0x70, 0, 0x80, 0, 0, 0, 0, 0, 0, 0xb1]);
    let mut entry = entry(one.row, "wallet.party.view", "x", &[]);
    entry["unit"] = json!("north");
    let answer = json!({ "version": "1", "assignments": [entry] });
    assert!(places(&book, &answer).is_empty());
    let right = |person, counts| Right {
        person,
        rights: Vec::new(),
        ended: false,
        counts,
        term: Term::Begun,
    };
    // One that has not begun, and one that the copy holds for somebody else.
    let other = person(9).row;
    for held in [right(one.row, false), right(other, true)] {
        book.rights.insert(id, held);
        assert!(places(&book, &answer).is_empty());
    }
    book.rights.insert(id, right(one.row, true));
    let found = places(&book, &answer);
    let place = Place {
        roles: BTreeSet::from(["viewer".to_owned()]),
        unit: Some("north".to_owned()),
    };
    assert_eq!(found.get(&one.row), Some(&place));

    let fresh = rights(
        book,
        kit_ids::Clock::now(&kit_ids::SystemClock)
            .unix_millis()
            .unsigned_abs(),
    );
    assert_eq!(
        fresh.place(who(&one)),
        None,
        "nothing has been told since the start"
    );
    *fresh.places.lock().unwrap() = found;
    assert_eq!(fresh.place(who(&one)), Some(place));
    let nobody = kit_ids::StaffId::from_bytes(*other.as_bytes()).unwrap();
    assert_eq!(fresh.place(nobody), Some(Place::default()));
    // Lists that are too old tell nothing.
    let old = self::rights(Book::default(), 1);
    old.places
        .lock()
        .unwrap()
        .clone_from(&fresh.places.lock().unwrap());
    assert_eq!(old.place(who(&one)), None);
}
