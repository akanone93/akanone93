// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The amount from which two different proofs are demanded (`modules/guard.md` §2.6), and the
//! person for whom a second signer confirms.

use proofs::{Money, ProofClass};

use super::bench::{Pair, Phone, money, policy_content};
use super::decision::{payment, quote, ready};
use crate::policy::{PolicyContent, bounds};
use crate::refusal::GuardError::EvidenceInvalid;
use crate::request::Evidence;

/// The amount and the charges of the payment of [`ready`].
const WHOLE: u64 = 50_500;

fn from(content: &mut PolicyContent, amount: u64) {
    content.two_proofs_from = vec![(ProofClass::Person, money(amount))];
}

// Verifies: GRD-001, GRD-002.
#[test]
fn from_the_amount_of_the_own_policy_one_proof_is_too_little() {
    let (mut cell, phone, request) = ready();
    from(&mut cell.registers.policy.content, WHOLE);
    assert_eq!(cell.refusal(&request), EvidenceInvalid);
    from(&mut cell.registers.policy.content, WHOLE + 1);
    assert!(cell.decide(&request).is_ok());
    // Where the policy names no amount, two proofs are demanded at every amount.
    cell.registers.policy.content.two_proofs_from.clear();
    assert_eq!(cell.refusal(&request), EvidenceInvalid);

    // The same proof twice is one.
    let mut twice = request.clone();
    let one = phone.confirm(&payment(), &quote(1));
    twice.evidence = vec![Evidence::Person(vec![one.clone(), one.clone()])];
    assert_eq!(cell.refusal(&twice), EvidenceInvalid);

    // A second trusted phone of the same person is another proof.
    let other = Phone {
        person: phone.person.clone(),
        approval: Pair::new(201),
        device: Pair::new(202),
    };
    cell.enrol(&other);
    let two = other.confirm(&payment(), &quote(1));
    twice.evidence = vec![Evidence::Person(vec![one, two])];
    assert!(cell.decide(&twice).is_ok());
}

// Verifies: GRD-033.
#[test]
fn an_amount_of_two_proofs_stands_once_and_raising_it_loosens() {
    let first = policy_content();
    let mut twice = first.clone();
    twice.two_proofs_from.push((ProofClass::Person, money(1)));
    assert!(!bounds::hold(&twice, Some(&first)));
    let mut staff = first.clone();
    staff.two_proofs_from = vec![(ProofClass::Staff, money(1))];
    assert!(!bounds::hold(&staff, Some(&first)));

    let mut old = first.clone();
    from(&mut old, 1_000);
    let changed = |amounts: Vec<Money>| {
        let mut new = old.clone();
        new.two_proofs_from = amounts
            .into_iter()
            .map(|amount| (ProofClass::Person, amount))
            .collect();
        bounds::loosens(&new, &old)
    };
    assert!(changed(vec![money(1_001)]));
    assert!(!changed(vec![money(999)]));
    assert!(!changed(Vec::new()));
    let mut none = old.clone();
    none.two_proofs_from.clear();
    assert!(bounds::loosens(&old, &none));

    let written = old.complete().unwrap();
    assert!(PolicyContent::read(&written).unwrap() == old);
}
