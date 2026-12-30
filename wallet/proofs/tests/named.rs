// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Contents that name more than their rows: the person for whom somebody else confirms, and the
//! first envelope of a new PIN at a registration.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Act, Channel, ConfirmedFor, Content, Entry, Hash, MovementType, Payment, PhoneAdd, Refusal,
    Step, content,
};
use support::confirm::{APPROVAL, CUSTOMER, QUOTE, SESSION, binding, payment};
use support::w;

fn made(facts: &impl Act, reference: &str, channel: Channel) -> Result<String, Refusal> {
    content(facts, &binding(reference), channel)?.write()
}

fn refused(facts: &impl Act, reference: &str) {
    assert_eq!(
        made(facts, reference, Channel::App).err(),
        Some(Refusal::Content)
    );
}

fn hand_over() -> Payment {
    Payment {
        movement: MovementType::CashOut,
        step: Step::HandOver,
        ..payment()
    }
}

// Verifies: PRF-006, PRF-019. What an agent confirms for a customer names the customer, so that
// it cannot serve another one. A sign-in names nobody else.
#[test]
fn a_hand_over_names_the_customer() {
    refused(&hand_over(), QUOTE);
    let for_party = |party: &str| ConfirmedFor {
        facts: hand_over(),
        party: w(party),
    };
    let other = "pty_01jv000000000000000000000d";
    let one = made(&for_party(CUSTOMER), QUOTE, Channel::App).unwrap();
    let two = made(&for_party(other), QUOTE, Channel::App).unwrap();
    assert_ne!(one, two);
    let read = Content::read(one.as_bytes()).unwrap();
    assert_eq!(read.for_party(), Some(&w(CUSTOMER)));
    let made_two = content(&for_party(other), &binding(QUOTE), Channel::App).unwrap();
    assert_eq!(made_two.compare(one.as_bytes()), Err(Refusal::Differs));
    let without = one.replace(&format!(r#""for":"{CUSTOMER}","#), "");
    assert_ne!(without, one);
    let read = Content::read(without.as_bytes());
    assert_eq!(read.err(), Some(Refusal::Content));
    let sign_in = ConfirmedFor {
        facts: Entry::SignIn,
        party: w(CUSTOMER),
    };
    refused(&sign_in, SESSION);
    let view = ConfirmedFor {
        facts: Entry::View,
        party: w(CUSTOMER),
    };
    let made = made(&view, SESSION, Channel::Ussd);
    assert_eq!(made.err(), Some(Refusal::Content));
}

// Verifies: PRF-019. At a registration `phone_add` names the first envelope of the new PIN, and
// only there.
#[test]
fn a_registration_names_the_first_envelope_and_a_further_phone_does_not() {
    let phone = |first_envelope| PhoneAdd {
        model: w("Model 7"),
        phone_key: Hash::of(b"key"),
        approval_key: None,
        first_envelope,
    };
    let envelope = Hash::of(b"envelope");
    let registration = "app_01jv0000000000000000000000";
    let text = made(&phone(Some(envelope)), registration, Channel::App).unwrap();
    let read = Content::read(text.as_bytes()).unwrap();
    assert_eq!(read.hash(), Some(envelope));
    refused(&phone(None), registration);
    for further in [SESSION, APPROVAL] {
        assert!(made(&phone(None), further, Channel::App).is_ok());
        refused(&phone(Some(envelope)), further);
        let moved = text.replace(registration, further);
        let read = Content::read(moved.as_bytes());
        assert_eq!(read.err(), Some(Refusal::Content), "{further}");
    }
}
