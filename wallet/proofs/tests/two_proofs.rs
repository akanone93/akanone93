// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Two proofs for one content, as `approve+` asks them: the same proof twice is one.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Channel, ConfirmedFor, Entry, MovementType, PayeeName, Payment, ProofKind, Refusal, Unspent,
};
use support::confirm::{CUSTOMER, QUOTE, SESSION, binding, payment};
use support::evidence::{Receiver, Sample, Way, person_key};
use support::{OTHER_P256, P256, w};

const OTHER_PERSON: &str = "pty_01jv000000000000000000000d";

/// A payment whose content is the same in the app and on USSD.
fn unnamed() -> Payment {
    Payment {
        movement: MovementType::ClaimTransfer,
        name: PayeeName::NotChecked(None),
        ..payment()
    }
}

fn channel(way: Way) -> Channel {
    if way == Way::Ussd {
        Channel::Ussd
    } else {
        Channel::App
    }
}

/// The checked confirmation of the enrolled person in one way.
fn given(way: Way) -> Unspent<Payment> {
    let binding = binding(QUOTE);
    let key = if way == Way::Signature {
        &OTHER_P256
    } else {
        &P256
    };
    let sample = Sample::new(&unnamed(), &binding, channel(way)).sign(key);
    let receiver = Receiver::new();
    sample
        .verify(way, unnamed(), &binding, &receiver.known())
        .unwrap()
}

/// The PIN of another person than the enrolled one, over the same payment for a company.
fn of(person: &str, facts: &ConfirmedFor<Payment>) -> Unspent<ConfirmedFor<Payment>> {
    let binding = binding(QUOTE);
    let mut sample = Sample::new(facts, &binding, Channel::App);
    sample.pin.subject = w(person);
    let mut receiver = Receiver::new();
    receiver.person.person = w(person);
    sample
        .verify(Way::Pin, facts.clone(), &binding, &receiver.known())
        .unwrap()
}

fn joined(one: Way, two: Way) -> Option<Refusal> {
    given(one).with_second(given(two)).err()
}

// Verifies: PRF-004. A single confirmation has one proof, also where it shows two kinds.
#[test]
fn a_checked_confirmation_says_which_proofs_it_has() {
    use ProofKind::{NetworkSign, PhoneSignature, PinProof};
    for (way, expected) in [
        (Way::Signature, [true, false, false]),
        (Way::Pin, [false, true, false]),
        (Way::Ussd, [false, true, true]),
    ] {
        let unspent = given(way);
        let usage = unspent.entry().entered();
        let approved = unspent.use_once(usage).unwrap();
        let proofs = approved.proofs();
        let found = [PhoneSignature, PinProof, NetworkSign].map(|kind| proofs.has(kind));
        assert_eq!(found, expected, "{way:?}");
        assert!(!proofs.two_different(), "{way:?}");
        assert_eq!(proofs.second_person(), None);
    }
}

// Verifies: PRF-004. The same proof twice is one.
#[test]
fn the_same_proof_twice_is_one() {
    let refused = Some(Refusal::Proof);
    assert_eq!(joined(Way::Signature, Way::Signature), refused);
    assert_eq!(joined(Way::Pin, Way::Pin), refused);
    assert_eq!(joined(Way::Ussd, Way::Ussd), refused);
    assert_eq!(joined(Way::Pin, Way::Ussd), refused);
    assert_eq!(joined(Way::Ussd, Way::Pin), refused);
}

// Verifies: PRF-004, PRF-006.
#[test]
fn a_signature_and_a_pin_are_two_proofs_and_count_once() {
    for (one, two) in [(Way::Signature, Way::Pin), (Way::Pin, Way::Signature)] {
        let both = given(one).with_second(given(two)).unwrap();
        let usage = both.entry().entered();
        let approved = both.use_once(usage).unwrap();
        let proofs = approved.proofs();
        assert!(proofs.two_different());
        assert!(proofs.has(ProofKind::PhoneSignature) && proofs.has(ProofKind::PinProof));
        assert_eq!(proofs.second_person(), None);
    }
    let both = given(Way::Pin).with_second(given(Way::Signature)).unwrap();
    let third = both.with_second(given(Way::Signature));
    assert_eq!(third.err(), Some(Refusal::Proof));
}

// Verifies: PRF-004. The approval key of another phone of the person is another proof.
#[test]
fn two_phones_of_one_person_are_two_proofs() {
    let binding = binding(QUOTE);
    let sample = Sample::new(&unnamed(), &binding, Channel::App).sign(&P256);
    let mut receiver = Receiver::new();
    receiver.person.approval_key = Some(person_key(&P256));
    let second = sample
        .verify(Way::Signature, unnamed(), &binding, &receiver.known())
        .unwrap();
    let both = given(Way::Signature).with_second(second);
    assert!(both.is_ok());
}

// Verifies: PRF-004, PRF-006. A second person counts only where the content names the one for
// whom it is confirmed.
#[test]
fn a_second_person_signs_only_a_content_that_names_for_whom() {
    let named = |party: &str| ConfirmedFor {
        facts: unnamed(),
        party: w(party),
    };
    let first = named(CUSTOMER);
    let both = of(CUSTOMER, &first)
        .with_second(of(OTHER_PERSON, &first))
        .unwrap();
    let usage = both.entry().entered();
    let approved = both.use_once(usage).unwrap();
    assert!(approved.proofs().two_different());
    assert_eq!(approved.proofs().second_person(), Some(&w(OTHER_PERSON)));

    let another = of(OTHER_PERSON, &named(OTHER_PERSON));
    let mixed = of(CUSTOMER, &first).with_second(another);
    assert_eq!(mixed.err(), Some(Refusal::Differs));

    let binding = binding(SESSION);
    let entry = |person: &str| {
        let mut sample = Sample::new(&Entry::SignIn, &binding, Channel::App);
        sample.pin.subject = w(person);
        let mut receiver = Receiver::new();
        receiver.person.person = w(person);
        let known = receiver.known();
        sample
            .verify(Way::Pin, Entry::SignIn, &binding, &known)
            .unwrap()
    };
    let unnamed = entry(CUSTOMER).with_second(entry(OTHER_PERSON));
    assert_eq!(unnamed.err(), Some(Refusal::Proof));
}
