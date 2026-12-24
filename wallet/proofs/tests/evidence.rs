// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The evidence of a confirmation: what a checking part accepts and refuses.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod support;

use proofs::{
    Act, Binding, Channel, Closed as _, Enrolled, Entry, Evidence, Hash, Method, Payment,
    PersonKey, PhoneAdd, PinChannel, PinProof, PinPurpose, Refusal, Release, Releases, Shown,
    SignedBytes, Word as _,
};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::confirm::{ActVisitor, QUOTE, SESSION, UNTIL, binding, every_act, payee, payment};
use support::evidence::{RELEASE, Receiver, Sample, Way, checked_pin, person_key, shown};
use support::{CELL, OTHER_CELL, OTHER_P256, P256, Register, STRANGER, unhex, w};

fn sample(channel: Channel) -> Sample {
    Sample::new(&payment(), &binding(QUOTE), channel)
}

fn judge(sample: &Sample, way: Way, receiver: &Receiver) -> Option<Refusal> {
    let checked = sample.check(way, payment(), &binding(QUOTE), &receiver.known());
    checked.err()
}

// Verifies: PRF-002, PRF-004.
#[test]
fn the_signed_bytes_are_three_hashes() {
    let content = b"content".as_slice();
    let signed = SignedBytes::new(&w(CELL), content, b"shown");
    let mut challenge = b"wallet person 1\0".to_vec();
    challenge.extend(CELL.bytes().chain([0]));
    challenge.extend(content);
    let hashes = [Hash::of(&challenge), Hash::of(content), Hash::of(b"shown")];
    assert_eq!(signed.challenge(), hashes[0]);
    assert_eq!(
        signed.as_bytes(),
        hashes.map(|hash| *hash.as_bytes()).concat()
    );
    assert_eq!(signed.as_bytes().len(), 96);
    assert_eq!(signed.hash(), Hash::of(signed.as_bytes()));
}

// Verifies: PRF-005.
#[test]
fn the_thumbprint_is_computed_from_the_key() {
    for (key, thumbprint) in [
        (&P256, "DOvxvJiAdIqVWIkFt5hDtCunXLF0BV4-JGv4f-ALSm0"),
        (&OTHER_P256, "oKIywvGUpTVTyxMQ3bwIIeQUudfr_CkLMjCE19ECD-U"),
    ] {
        assert_eq!(person_key(key).thumbprint().write(), thumbprint);
    }
    let public = unhex(P256.public);
    for wrong in [&public[1..], &public[..64], &unhex(STRANGER.public), &[]] {
        assert_eq!(PersonKey::new(wrong).err(), Some(Refusal::Key));
    }
}

// Verifies: PRF-004, PRF-015, PRF-018.
#[test]
fn a_right_confirmation_gives_an_approval() {
    let receiver = Receiver::new();
    for (way, channel, key) in [
        (Way::Signature, Channel::App, &OTHER_P256),
        (Way::Pin, Channel::App, &P256),
        (Way::Ussd, Channel::Ussd, &P256),
    ] {
        let sample = sample(channel).sign(key);
        let approved = sample
            .check(way, payment(), &binding(QUOTE), &receiver.known())
            .unwrap();
        assert!(*approved.facts() == payment() && *approved.shown() == shown());
        assert_eq!(approved.content().write().unwrap(), sample.content);
        assert_eq!(approved.signed_hash(), sample.signed().hash());
        assert_eq!(*approved.person(), receiver.person.person);
        assert_eq!(format!("{approved:?}"), "Approved(..)");
    }
}

struct EveryAct(Receiver);

impl ActVisitor for EveryAct {
    fn visit<A: Act + Clone>(&mut self, name: &str, facts: &A, reference: &str, channel: Channel) {
        if name == "enrolment of a phone" {
            return;
        }
        let binding = binding(reference);
        let right = Sample::new(facts, &binding, channel);
        let way = if channel == Channel::Ussd {
            Way::Ussd
        } else {
            Way::Pin
        };
        let check = |sample: &Sample| {
            let approved = sample.check(way, facts.clone(), &binding, &self.0.known());
            approved.err()
        };
        assert_eq!(check(&right), None, "{name}");
        for purpose in PinPurpose::ALL.iter().copied() {
            let mut other = right.clone();
            other.pin.purpose = purpose;
            let refusal = (purpose != right.pin.purpose).then_some(Refusal::Proof);
            assert_eq!(check(&other), refusal, "{name}");
        }
    }
}

// Verifies: PRF-004, PRF-018. A PIN that was asked for something else does not count.
#[test]
fn the_purpose_follows_from_the_act() {
    every_act(&mut EveryAct(Receiver::new()));
}

// Verifies: PRF-004.
// Example: PRF-004/a.
#[test]
fn an_invented_signature_is_refused() {
    let receiver = Receiver::new();
    for way in [Way::Signature, Way::Pin] {
        let key = if way == Way::Pin { &P256 } else { &OTHER_P256 };
        let right = sample(Channel::App).sign(key);
        assert_eq!(judge(&right, way, &receiver), None);
        for place in [0, 31, 32, 63] {
            let mut forged = right.clone();
            forged.signature[place] ^= 1;
            assert_eq!(judge(&forged, way, &receiver), Some(Refusal::Signature));
        }
        let mut zero = right.clone();
        zero.signature = [0; 64];
        assert_eq!(judge(&zero, way, &receiver), Some(Refusal::Signature));
        let mut foreign = right.clone();
        foreign.signature = STRANGER.sign(right.signed().as_bytes());
        assert_eq!(judge(&foreign, way, &receiver), Some(Refusal::Signature));
    }
}

// Verifies: PRF-004.
// Example: PRF-004/b.
#[test]
fn a_confirmation_for_another_cell_is_refused() {
    let receiver = Receiver::new();
    for (way, key) in [(Way::Signature, &OTHER_P256), (Way::Pin, &P256)] {
        let mut other = sample(Channel::App);
        other.cell = w(OTHER_CELL);
        let refusal = judge(&other.sign(key), way, &receiver);
        assert_eq!(refusal, Some(Refusal::Signature));
    }
    let mut hidden = sample(Channel::App);
    hidden.cell = w(OTHER_CELL);
    let mut hidden = hidden.sign(&P256);
    hidden.cell = w(CELL);
    assert_eq!(
        judge(&hidden, Way::Pin, &receiver),
        Some(Refusal::Signature)
    );
    let mut ussd = sample(Channel::Ussd);
    ussd.cell = w(OTHER_CELL);
    let mut ussd = ussd.sign(&P256);
    ussd.cell = w(CELL);
    assert_eq!(judge(&ussd, Way::Ussd, &receiver), Some(Refusal::Proof));
}

// Verifies: PRF-005.
// Example: PRF-005/a.
#[test]
fn a_key_that_is_not_enrolled_is_refused() {
    let mut receiver = Receiver::new();
    let approval = sample(Channel::App).sign(&P256);
    let refused = judge(&approval, Way::Signature, &receiver);
    assert_eq!(
        refused,
        Some(Refusal::Key),
        "the phone key is no approval key"
    );
    let pin = sample(Channel::App).sign(&OTHER_P256);
    assert_eq!(judge(&pin, Way::Pin, &receiver), Some(Refusal::Key));
    let mut renamed = approval;
    renamed.key = person_key(&OTHER_P256).thumbprint();
    let refused = judge(&renamed, Way::Signature, &receiver);
    assert_eq!(refused, Some(Refusal::Signature));
    receiver.person = Enrolled {
        phone_key: None,
        approval_key: None,
        ..receiver.person
    };
    for (way, key) in [(Way::Signature, &OTHER_P256), (Way::Pin, &P256)] {
        let right = sample(Channel::App).sign(key);
        assert_eq!(judge(&right, way, &receiver), Some(Refusal::Key));
    }
}

fn changed_pins(right: &PinProof) -> [PinProof; 4] {
    let other = |change: fn(&mut PinProof)| {
        let mut pin = right.clone();
        change(&mut pin);
        pin
    };
    [
        other(|pin| pin.subject = w("pty_01jv0000000000000000000001")),
        other(|pin| pin.signed_hash = Hash::of(b"other")),
        other(|pin| pin.device = w("device-2")),
        other(|pin| {
            pin.channel = match pin.channel {
                PinChannel::App => PinChannel::Ussd,
                PinChannel::Ussd => PinChannel::App,
            }
        }),
    ]
}

// Verifies: PRF-004, PRF-015.
#[test]
fn a_pin_proof_for_something_else_is_refused() {
    let receiver = Receiver::new();
    for (way, channel) in [(Way::Pin, Channel::App), (Way::Ussd, Channel::Ussd)] {
        let right = sample(channel);
        for pin in changed_pins(&right.pin) {
            let mut other = right.clone();
            other.pin = pin;
            assert_eq!(judge(&other, way, &receiver), Some(Refusal::Proof));
        }
    }
}

// Verifies: PRF-015. A PIN proof from the app is worth nothing without the signature of the phone.
#[test]
fn a_pin_from_the_app_does_not_pass_as_one_from_ussd() {
    let receiver = Receiver::new();
    let app = sample(Channel::App);
    assert_eq!(judge(&app, Way::Ussd, &receiver), Some(Refusal::Differs));
    let mut free = payment();
    free.name = proofs::PayeeName::NotChecked(None);
    let binding = binding(QUOTE);
    let app = Sample::new(&free, &binding, Channel::App);
    let ussd = Sample::new(&free, &binding, Channel::Ussd);
    assert_eq!(app.content, ussd.content);
    let checked = app.check(Way::Ussd, free, &binding, &receiver.known());
    assert_eq!(checked.err(), Some(Refusal::Proof));
}

// Verifies: PRF-020.
// Example: PRF-020/a.
#[test]
fn a_release_that_is_not_approved_is_refused() {
    let receiver = Receiver::new();
    for other in [
        Shown {
            release: w("sha256:release-8"),
            ..shown()
        },
        Shown {
            language: w("fr"),
            ..shown()
        },
    ] {
        for (way, channel) in [(Way::Pin, Channel::App), (Way::Ussd, Channel::Ussd)] {
            let mut sample = sample(channel);
            sample.shown = other.write().unwrap();
            let refusal = judge(&sample.sign(&P256), way, &receiver);
            assert_eq!(refusal, Some(Refusal::Release));
        }
    }
    let nothing = Receiver {
        releases: Releases::default(),
        ..Receiver::new()
    };
    let refusal = judge(&sample(Channel::App), Way::Pin, &nothing);
    assert_eq!(refusal, Some(Refusal::Release));
    let release = || Release {
        digest: w(RELEASE),
        languages: vec![w("en")],
    };
    let twice = Releases::new(vec![release(), release()]);
    assert_eq!(twice.err(), Some(Refusal::Release));
}

// Verifies: PRF-003, PRF-020.
#[test]
fn what_was_shown_has_one_form() {
    let text = shown().write().unwrap();
    assert!(Shown::read(text.as_bytes()).unwrap() == shown());
    for (one, other, refusal) in [
        (":", ": ", Refusal::Form),
        (r#""language":"am","#, "", Refusal::Content),
        (r#""am""#, r#""""#, Refusal::Form),
        (r#""am""#, r#""a""#, Refusal::Content),
        (r#""am""#, r#""am-""#, Refusal::Content),
        (r#""am""#, r#""am_ET""#, Refusal::Content),
        (r#""release""#, r#""note":"x","release""#, Refusal::Content),
        ("release-7", &"7".repeat(1024), Refusal::Size),
    ] {
        let changed = text.replacen(one, other, 1);
        assert_ne!(changed, text);
        assert_eq!(
            Shown::read(changed.as_bytes()).err(),
            Some(refusal),
            "{other}"
        );
    }
    for language in ["en", "zh-Hant-TW", "es-419", "gsw"] {
        assert!(proofs::Language::read(language).is_ok());
    }
}

// Verifies: PRF-006, PRF-018.
// Example: PRF-006/b.
#[test]
fn other_facts_than_the_confirmed_ones_are_refused() {
    let receiver = Receiver::new();
    let other = Payment {
        payee: payee("phone:+251911223345", None),
        ..payment()
    };
    for (way, channel) in [(Way::Pin, Channel::App), (Way::Ussd, Channel::Ussd)] {
        let binding = binding(QUOTE);
        let checked = sample(channel).check(way, other.clone(), &binding, &receiver.known());
        assert_eq!(checked.err(), Some(Refusal::Differs));
    }
    let long = Binding {
        until: w("2026-12-22T09:20:04.121Z"),
        ..binding(QUOTE)
    };
    let checked = sample(Channel::App).check(Way::Pin, payment(), &long, &receiver.known());
    assert_eq!(checked.err(), Some(Refusal::Differs));
}

// Verifies: PRF-006.
#[test]
fn a_confirmation_ends() {
    let mut receiver = Receiver::new();
    receiver.now = w("2026-12-22T09:20:04.119Z");
    assert_eq!(judge(&sample(Channel::App), Way::Pin, &receiver), None);
    receiver.now = w(UNTIL);
    let refusal = judge(&sample(Channel::App), Way::Pin, &receiver);
    assert_eq!(refusal, Some(Refusal::Time));
}

// Verifies: PRF-007.
// Example: PRF-007/a.
#[test]
fn a_confirmation_counts_once() {
    let receiver = Receiver::new();
    let sample = sample(Channel::App);
    let proof = checked_pin(&sample.pin);
    let evidence = Evidence {
        content: sample.content.as_bytes(),
        shown: sample.shown.as_bytes(),
        challenge: sample.signed().challenge(),
        device: &sample.device,
        method: Method::Pin {
            key: sample.key,
            signature: &sample.signature,
            proof: &proof,
        },
    };
    for (usage, refusal) in [
        (Register::First, None),
        (Register::SameBytes, Some(Refusal::Repeated)),
        (Register::OtherBytes, Some(Refusal::Repeated)),
        (Register::Silent, Some(Refusal::Unsure)),
    ] {
        let unspent = evidence
            .verify(payment(), &binding(QUOTE), &receiver.known())
            .unwrap();
        let entry = unspent.entry();
        assert_eq!(entry.name().write(), QUOTE);
        assert_eq!(entry.hash(), sample.signed().hash());
        assert_eq!(entry.until(), binding(QUOTE).until);
        assert_eq!(format!("{unspent:?}"), "Unspent(..)");
        assert_eq!(unspent.use_once(usage.answers(entry)).err(), refusal);
    }
    let verified = |reference| {
        let sample = Sample::new(&payment(), &binding(reference), Channel::App);
        let proof = checked_pin(&sample.pin);
        let evidence = Evidence {
            content: sample.content.as_bytes(),
            challenge: sample.signed().challenge(),
            method: Method::Pin {
                key: sample.key,
                signature: &sample.signature,
                proof: &proof,
            },
            ..evidence
        };
        let verified = evidence.verify(payment(), &binding(reference), &receiver.known());
        verified.unwrap()
    };
    let (one, other) = (verified(QUOTE), verified("qte_01jv0000000000000000000001"));
    let refused = one.use_once(other.entry().entered()).err();
    assert_eq!(refused, Some(Refusal::Unsure));
    let wrong = Evidence {
        challenge: Hash::of(b"other"),
        ..evidence
    };
    let checked = wrong.verify(payment(), &binding(QUOTE), &receiver.known());
    assert_eq!(checked.err(), Some(Refusal::Signature));
}

// Verifies: PRF-005.
#[test]
fn a_phone_is_enrolled_with_the_pin_and_the_key_that_the_content_names() {
    let receiver = Receiver::new();
    let binding = binding(SESSION);
    let phone = |key: Hash| PhoneAdd {
        model: w("Model 7"),
        phone_key: key,
        approval_key: None,
        first_envelope: None,
    };
    let check = |facts: PhoneAdd, way, key| {
        let sample = Sample::new(&facts, &binding, Channel::App).sign(key);
        sample.check(way, facts, &binding, &receiver.known()).err()
    };
    let (own, other) = (
        person_key(&P256).thumbprint(),
        person_key(&OTHER_P256).thumbprint(),
    );
    assert_eq!(check(phone(own), Way::Pin, &P256), None);
    assert_eq!(check(phone(other), Way::Pin, &P256), Some(Refusal::Key));
    let refused = check(phone(other), Way::Signature, &OTHER_P256);
    assert_eq!(refused, Some(Refusal::Proof));
    let entry = Sample::new(&Entry::PinNew, &binding, Channel::App).sign(&OTHER_P256);
    let checked = entry.check(Way::Signature, Entry::PinNew, &binding, &receiver.known());
    assert_eq!(checked.err(), Some(Refusal::Proof));
}

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(6), failure_persistence: None, ..ProptestConfig::default()
    })]

    // Verifies: PRF-004, PRF-006. One changed byte of content or shown never passes.
    #[test]
    fn a_changed_byte_is_refused(place in any::<prop::sample::Index>(), letter in "[ -~]", first in any::<bool>()) {
        let receiver = Receiver::new();
        let mut sample = sample(Channel::App);
        let text = if first { &mut sample.content } else { &mut sample.shown };
        let place = place.index(text.len());
        prop_assume!(text.get(place..=place).is_some_and(|old| old != letter));
        text.replace_range(place..=place, &letter);
        prop_assert!(judge(&sample, Way::Pin, &receiver).is_some());
    }
}
