// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes the files in `vectors/` that belong to confirmations, permits and staff. The tests of
//! `confirm_vectors.rs` read them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Act, Amount, Channel, Closed as _, Effect, Hash, Object, Permit, StaffContent, StaffKind,
    Value, Word as _, content,
};
use support::confirm::{ActVisitor, DESTINATIONS, QUOTE, UNTIL, binding, every_act, payment};
use support::evidence::{Sample, Way, person_key, shown};
use support::files::{hex, outcome, parts, row, write};
use support::meaning::{Meaning as _, code};
use support::permitted::{Transfer, permit_for, request_for};
use support::person::staff_content;
use support::samples::INSTRUCTION_ID;
use support::values::{RIGHT, WRONG};
use support::wrong::wrong_contents;
use support::{
    ED25519, MADE, OTHER_CELL, OTHER_P256, P256, PERMIT_ID, common, common_of, instruction, w,
};

struct Contents(Vec<Object>);

impl ActVisitor for Contents {
    fn visit<A: Act + Clone>(&mut self, name: &str, facts: &A, reference: &str, channel: Channel) {
        let content = content(facts, &binding(reference), channel).unwrap();
        self.0.push(row(&[
            ("expect", "ok"),
            ("name", &format!("{name}, {}", channel.write())),
            ("text", &content.write().unwrap()),
        ]));
    }
}

fn contents() -> Vec<Object> {
    let mut rows = Contents(Vec::new());
    every_act(&mut rows);
    for (name, refusal, text) in wrong_contents() {
        let expect = refusal.write();
        rows.0.push(row(&[
            ("expect", &expect),
            ("name", &name),
            ("text", &text),
        ]));
    }
    rows.0
}

fn values() -> Vec<Object> {
    let mut rows = Vec::new();
    for (lists, expect) in [(RIGHT, "ok"), (WRONG, "content")] {
        for (kind, texts) in lists {
            for text in texts.iter().filter(|text| !text.is_empty()) {
                let kind = kind.write();
                rows.push(row(&[("expect", expect), ("type", &kind), ("value", text)]));
            }
        }
    }
    rows
}

fn destinations() -> Vec<Object> {
    let object = |(to, label, _, kind, value): &(&str, &str, &str, &str, &str)| {
        let mut object = row(&[("to", to), ("type", kind), ("value", value)]);
        if !label.is_empty() {
            object
                .put("label", Value::Text((*label).to_owned()))
                .unwrap();
        }
        object
    };
    DESTINATIONS.iter().map(object).collect()
}

/// One line of `evidence.json`.
fn evidence(name: &str, expect: &str, way: Way, sample: &Sample, now: &str) -> Object {
    let signed = sample.signed();
    let (cell, device) = (sample.cell.write(), sample.device.as_str());
    let (challenge, sh) = (signed.challenge().write(), signed.hash().write());
    let bytes = hex(signed.as_bytes());
    let mut members = vec![
        ("cell_of_signer", cell.as_str()),
        ("challenge", &challenge),
        ("content", &sample.content),
        ("device", device),
        ("expect", expect),
        ("name", name),
        ("now", now),
        ("sh", &sh),
        ("shown", &sample.shown),
        ("signed_bytes_hex", &bytes),
    ];
    let (key, signature) = (sample.key.write(), hex(&sample.signature));
    if way != Way::Ussd {
        members.extend([("thumbprint", key.as_str()), ("signature_hex", &signature)]);
    }
    let method = if way == Way::Signature {
        "signature"
    } else {
        "pin"
    };
    members.push(("method", method));
    let mut row = row(&members);
    if way != Way::Signature {
        let made = ED25519.make(&common_of("pin-1", &sample.pin), &sample.pin);
        row.put("pin_proof", parts(made.as_str())).unwrap();
    }
    row
}

fn evidences() -> Vec<Object> {
    let sample = |channel| Sample::new(&payment(), &binding(QUOTE), channel);
    let (app, ussd) = (sample(Channel::App), sample(Channel::Ussd));
    let approval = app.clone().sign(&OTHER_P256);
    let changed = |from: &Sample, change: fn(&mut Sample)| {
        let mut sample = from.clone();
        change(&mut sample);
        sample
    };
    let other_cell = changed(&app, |sample| sample.cell = w(OTHER_CELL)).sign(&P256);
    let release = changed(&app, |sample| {
        let mut other = shown();
        other.release = w("sha256:release-8");
        sample.shown = other.write().unwrap();
    })
    .sign(&P256);
    let more = changed(&app, |sample| {
        sample.content = sample.content.replace("500.00", "400.00");
    })
    .sign(&P256);
    let borrowed = changed(&approval, |sample| {
        sample.key = person_key(&P256).thumbprint();
    });
    let person = changed(&app, |sample| {
        sample.pin.subject = w("pty_01jv0000000000000000000001");
    });
    let purpose = changed(&app, |sample| sample.pin.purpose = proofs::PinPurpose::View);
    let bytes = changed(&ussd, |sample| sample.pin.signed_hash = Hash::of(b"other"));
    let zeros = changed(&app, |sample| sample.signature = [0; 64]);
    [
        ("finger or face", "ok", Way::Signature, &approval, MADE),
        ("PIN in the app", "ok", Way::Pin, &app, MADE),
        ("PIN on USSD", "ok", Way::Ussd, &ussd, MADE),
        ("a signature of zeros", "signature", Way::Pin, &zeros, MADE),
        (
            "made for another cell",
            "signature",
            Way::Pin,
            &other_cell,
            MADE,
        ),
        (
            "the phone key as approval key",
            "key",
            Way::Signature,
            &app,
            MADE,
        ),
        (
            "another key than the named one",
            "signature",
            Way::Pin,
            &borrowed,
            MADE,
        ),
        (
            "a release that is not approved",
            "release",
            Way::Pin,
            &release,
            MADE,
        ),
        (
            "another amount than the facts",
            "differs",
            Way::Pin,
            &more,
            MADE,
        ),
        (
            "the PIN of another person",
            "proof",
            Way::Pin,
            &person,
            MADE,
        ),
        (
            "a PIN for another purpose",
            "proof",
            Way::Pin,
            &purpose,
            MADE,
        ),
        ("a PIN for other bytes", "proof", Way::Ussd, &bytes, MADE),
        ("after its end", "time", Way::Pin, &app, UNTIL),
    ]
    .map(|(name, expect, way, sample, now)| evidence(name, expect, way, sample, now))
    .into()
}

/// One line of `permits.json`.
fn permitted(name: &str, expect: &str, request: &Transfer, permit: &Permit, now: &str) -> Object {
    let order = ED25519.make(&common(INSTRUCTION_ID), &instruction());
    let permit = ED25519.make::<Permit>(&common(PERMIT_ID), permit);
    let (amount, currency) = (request.amount.write(), request.currency.write());
    let mut row = row(&[
        ("amount", &amount),
        ("connector", request.connector.as_ref().unwrap().as_str()),
        ("currency", &currency),
        ("expect", expect),
        ("name", name),
        ("now", now),
        ("op", request.op.as_ref().unwrap().as_str()),
        ("request_key", request.request_key.as_str()),
        ("to", request.to.as_str()),
    ]);
    row.put("instruction", parts(order.as_str())).unwrap();
    row.put("permit", parts(permit.as_str())).unwrap();
    row
}

fn permits() -> Vec<Object> {
    let ordered = instruction();
    let statement = ED25519.make::<_>(&common(INSTRUCTION_ID), &ordered);
    let right = permit_for(&ordered, Hash::of(statement.as_str().as_bytes()));
    let asked = request_for(&ordered);
    let more = Amount::new(500_000).unwrap();
    let other = Permit {
        instruction: Hash::of(b"other"),
        ..right.clone()
    };
    let dearer = Permit {
        amount: more,
        ..right.clone()
    };
    let request = |change: fn(&mut Transfer)| {
        let mut request = asked.clone();
        change(&mut request);
        request
    };
    let end = common(PERMIT_ID).exp.write();
    vec![
        permitted("everything fits", "ok", &asked, &right, MADE),
        permitted(
            "a permit for another instruction",
            "permit",
            &asked,
            &other,
            MADE,
        ),
        permitted(
            "a permit for another amount",
            "permit",
            &asked,
            &dearer,
            MADE,
        ),
        permitted(
            "a request for another amount",
            "permit",
            &request(|request| request.amount = Amount::new(500_000).unwrap()),
            &right,
            MADE,
        ),
        permitted(
            "a request to another destination",
            "permit",
            &request(|request| request.to = w("phone:+251911223345")),
            &right,
            MADE,
        ),
        permitted(
            "a request with another key",
            "permit",
            &request(|request| request.request_key = w("key-2")),
            &right,
            MADE,
        ),
        permitted(
            "a request to another connector",
            "permit",
            &request(|request| request.connector = Some(w("switch-2"))),
            &right,
            MADE,
        ),
        permitted("from not_after on", "time", &asked, &right, &end),
    ]
}

fn staff() -> Vec<Object> {
    let plain = staff_content(br#"{"fee_percent":"1"}"#);
    let mut money = plain.clone();
    money.amount = Some(Amount::new(50_000).unwrap());
    money.currency = Some(w("ETB"));
    money.to = Some(w("lac_01jv0000000000000000000000"));
    let nonce = [7; 32];
    let mut rows = Vec::new();
    let mut right = vec![("a change of a fee".to_owned(), plain.clone())];
    for (kind, effect) in StaffKind::ALL.iter().zip(Effect::ALL.iter().cycle()) {
        let content = StaffContent {
            kind: *kind,
            effect: *effect,
            ..money.clone()
        };
        right.push((format!("{} with money", code(kind)), content));
    }
    for (name, content) in right {
        let mut line = row(&[
            ("challenge", &content.challenge(&nonce).unwrap().write()),
            ("expect", "ok"),
            ("name", &name),
            ("nonce_hex", &hex(&nonce)),
            ("text", &content.write().unwrap()),
        ]);
        line.put("values", Value::List(content.meaning())).unwrap();
        rows.push(line);
    }
    let text = money.write().unwrap();
    for (name, from, to) in [
        ("an amount without a currency", r#""currency":"ETB","#, ""),
        ("an unknown kind", r#""kind":"config""#, r#""kind":"other""#),
        ("no effect", r#""effect":"neutral","#, ""),
        ("a note", r#""op":"#, r#""note":"x","op":"#),
        ("white space", ":", ": "),
        ("an end before the start", "2026-12-23", "2026-12-21"),
    ] {
        let changed = text.replacen(from, to, 1);
        assert_ne!(changed, text, "{name}");
        let refusal = StaffContent::read(changed.as_bytes()).err();
        rows.push(row(&[
            ("expect", &outcome(refusal)),
            ("name", name),
            ("text", &changed),
        ]));
    }
    rows
}

#[test]
#[ignore = "writes the files that the other tests read"]
fn write_the_vectors_of_confirmations() {
    write("contents.json", &contents());
    write("values.json", &values());
    write("destinations.json", &destinations());
    write("evidence.json", &evidences());
    write("permits.json", &permits());
    write("staff.json", &staff());
}
