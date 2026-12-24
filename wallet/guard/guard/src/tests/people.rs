// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The class `person`: every way to confirm, each part of it wrong in turn, and the property that
//! no change of one field of a good request ends in a permit.

use proofs::{
    Amount, Channel, Closed as _, Currency, Date, Exit, Hash, Instruction, InstructionId,
    LoanAccept, MovementType, Owner, PinChannel, PinProof, PinPurpose, PinWay, ProofClass,
    SignedBytes, Word as _, content,
};
use proptest::prelude::*;

use super::bench::instruct;
use super::bench::{Phone, TO, asks, books, id, money, name, noon, party, shown, text};
use super::cell::Cell;
use super::decision::{payment, quote, ready};
use super::staff::ACCOUNT;
use crate::decision::facts::Registered;
use crate::refusal::GuardError::{
    self, ContentDiffers, EvidenceInvalid, InstructionInvalid, KeyUnknown, NotOwner,
};
use crate::request::{Confirmation, ConfirmationMethod, Evidence, PermitRequest};
use crate::time::{DAY, HOUR, MINUTE, after, before};

/// The request with this one confirmation instead of the good one.
fn with(request: &PermitRequest, confirmation: Confirmation) -> PermitRequest {
    PermitRequest {
        evidence: vec![Evidence::Person(vec![confirmation])],
        ..request.clone()
    }
}

/// A confirmation with PIN and phone key, and the word of the PIN service changed by the test.
fn by_pin(cell: &Cell, phone: &Phone, change: impl FnOnce(&mut PinProof)) -> Confirmation {
    let mut confirmation = phone.confirm(&payment(), &quote(1));
    let signed = SignedBytes::new(
        &cell.home.cell,
        confirmation.content.as_bytes(),
        confirmation.shown.as_bytes(),
    );
    confirmation.method = ConfirmationMethod::Pin;
    confirmation.signature = Some(phone.device.sign(signed.as_bytes()));
    confirmation.key = Some(phone.device.thumbprint());
    confirmation.pin_proof = Some(cell.pin(1, &phone.person, signed.hash(), change));
    confirmation
}

// Verifies: GRD-002.
#[test]
fn a_pin_with_the_phone_key_confirms_and_each_part_of_the_proof_counts() {
    let (cell, phone, request) = ready();
    let refused = |confirmation| cell.refusal(&with(&request, confirmation));
    assert!(
        cell.decide(&with(&request, by_pin(&cell, &phone, |_| ())))
            .is_ok()
    );
    let changed = |change: fn(&mut PinProof)| refused(by_pin(&cell, &phone, change));
    assert_eq!(changed(|p| p.subject = party(2)), EvidenceInvalid);
    assert_eq!(changed(|p| p.purpose = PinPurpose::SignIn), EvidenceInvalid);
    assert_eq!(changed(|p| p.channel = PinChannel::Ussd), EvidenceInvalid);
    assert_eq!(changed(|p| p.device = text("device-2")), EvidenceInvalid);
    assert_eq!(
        changed(|p| p.signed_hash = Hash::of(b"other")),
        EvidenceInvalid
    );
    let mut without = by_pin(&cell, &phone, |_| ());
    without.pin_proof = None;
    assert_eq!(refused(without), EvidenceInvalid);
    // The approval key signs, and the PIN is said on top of it.
    let mut wrong = phone.confirm(&payment(), &quote(1));
    wrong.method = ConfirmationMethod::Pin;
    wrong.pin_proof = by_pin(&cell, &phone, |_| ()).pin_proof;
    assert_eq!(refused(wrong), EvidenceInvalid);
    let good = by_pin(&cell, &phone, |_| ());
    let mut later = ready().0;
    later.now = after(noon(), 6 * MINUTE);
    later.enrol(&phone);
    let mut request = request.clone();
    request.instruction = later.instruction(|_| ());
    request.payee_statement = Some(later.payee(1, TO, "Abebe Bikila", proofs::Match::Exact));
    assert_eq!(later.refusal(&with(&request, good)), EvidenceInvalid);
}

// Verifies: GRD-011.
#[test]
fn a_recovered_pin_starts_the_quiet_period_although_nobody_reports_it() {
    let (cell, phone, request) = ready();
    let recovered = by_pin(&cell, &phone, |proof| {
        proof.set_by = PinWay::Recovered;
        proof.set_at = before(noon(), HOUR);
    });
    let decided = cell.decide(&with(&request, recovered)).unwrap();
    assert!(decided.grant.quiet);
}

// Verifies: GRD-002.
#[test]
fn keys_releases_and_shown_bytes_are_judged() {
    let (cell, phone, request) = ready();
    let good = || phone.confirm(&payment(), &quote(1));
    let changed = |change: fn(&mut crate::people::RegisteredKey)| {
        let (mut cell, phone, request) = ready();
        let key = phone.approval.thumbprint().write();
        change(cell.registers.keys.get_mut(&key).unwrap());
        cell.refusal(&request)
    };
    assert_eq!(changed(|k| k.ended = true), EvidenceInvalid);
    assert!(matches!(
        changed(|k| k.waiting = true),
        GuardError::KeyWaiting { .. }
    ));
    assert_eq!(changed(|k| k.party = party(2)), EvidenceInvalid);
    assert_eq!(
        changed(|k| k.kind = crate::people::KeyKind::Phone),
        EvidenceInvalid
    );
    let refused = |cell: &Cell, c| cell.refusal(&with(&request, c));
    let mut unknown = good();
    unknown.key = Some(Hash::of(b"nobody"));
    assert_eq!(refused(&cell, unknown), KeyUnknown);
    let mut challenge = good();
    challenge.challenge = Hash::of(b"other");
    assert_eq!(refused(&cell, challenge), EvidenceInvalid);
    let mut other = good();
    other.shown = shown().replace("release-one", "release-two");
    assert_eq!(refused(&cell, other), EvidenceInvalid);
    let mut nothing = good();
    nothing.signature = None;
    assert_eq!(refused(&cell, nothing), EvidenceInvalid);
    // Another cell: the same words were signed for another one.
    let mut elsewhere = ready().0;
    elsewhere.enrol(&phone);
    elsewhere.home.cell = id("cel", 9);
    assert_eq!(elsewhere.refusal(&request), InstructionInvalid);
    // The same proof twice is not two proofs; two with another key or method are.
    let two = |second: Confirmation| {
        let mut request = request.clone();
        request.evidence = vec![Evidence::Person(vec![good(), second])];
        cell.decide(&request).map(|_| ())
    };
    assert_eq!(two(good()), Err(EvidenceInvalid));
    assert_eq!(two(by_pin(&cell, &phone, |_| ())), Ok(()));
    let mut three = request.clone();
    three.evidence = vec![Evidence::Person(vec![good(), good(), good()])];
    assert_eq!(cell.refusal(&three), EvidenceInvalid);
}

// Verifies: GRD-003.
#[test]
fn a_confirmation_for_another_account_holder_or_time_is_refused() {
    let (mut cell, phone, request) = ready();
    let mut theirs = payment();
    theirs.from = Some(proofs::Line::read("Selam Trading").unwrap());
    let confirmed = phone.confirm(&theirs, &quote(1));
    assert_eq!(cell.refusal(&with(&request, confirmed)), ContentDiffers);
    // Another account of the watch than the one of the instruction.
    cell.books.cover.as_mut().unwrap().account = id("lac", 2);
    assert_eq!(cell.refusal(&request), GuardError::NotCovered);
    cell.books = books(party(1));
    // The confirmation has run out.
    cell.now = after(noon(), 2 * HOUR);
    let at = cell.now;
    cell.books.heard = Some(crate::decision::settle::Heard { at, received: at });
    let mut late = request.clone();
    late.instruction = cell.instruction(|_| ());
    late.payee_statement = Some(cell.payee(2, TO, "Abebe Bikila", proofs::Match::Exact));
    assert_eq!(cell.refusal(&late), EvidenceInvalid);
}

/// The payer of an outlet of USSD: no key, the PIN service alone.
fn by_ussd(cell: &Cell, phone: &Phone) -> Confirmation {
    let written = content(&payment(), &quote(1), Channel::Ussd)
        .unwrap()
        .write()
        .unwrap();
    let mut confirmation = phone.sign(written);
    let signed = SignedBytes::new(
        &cell.home.cell,
        confirmation.content.as_bytes(),
        confirmation.shown.as_bytes(),
    );
    confirmation.method = ConfirmationMethod::Pin;
    (confirmation.signature, confirmation.key) = (None, None);
    confirmation.to_name = Some(name("Abebe Bikila"));
    let proof = |p: &mut PinProof| p.channel = PinChannel::Ussd;
    confirmation.pin_proof = Some(cell.pin(2, &phone.person, signed.hash(), proof));
    confirmation
}

// Verifies: GRD-002.
#[test]
fn ussd_confirms_with_the_pin_alone_and_has_its_own_cap() {
    let (mut cell, phone, request) = ready();
    let request = with(&request, by_ussd(&cell, &phone));
    let decided = cell.decide(&request).unwrap();
    assert!(decided.backed.ussd);
    let mut other = request.clone();
    if let Some(Evidence::Person(confirmations)) = other.evidence.first_mut() {
        confirmations[0].to_name = Some(name("Sara Bekele"));
    }
    assert_eq!(cell.refusal(&other), ContentDiffers);
    for cap in &mut cell.registers.policy.content.caps {
        if cap.kind == crate::policy::CapKind::UssdDay {
            cap.value = crate::policy::CapValue::Amount(money(40_000));
        }
    }
    assert!(matches!(
        cell.refusal(&request),
        GuardError::CapReached { .. }
    ));
}

fn lent(cell: &Cell) -> PermitRequest {
    let contract = LoanAccept {
        amount: money(50_000),
        total: money(55_000),
        last_day: Date::new(2027, 6, 1).unwrap(),
        contract: Hash::of(b"contract"),
    };
    let borrower = Phone::new(1);
    let instruction = cell.instruction(|body| {
        body.act = text("loan_disbursement");
        body.exit = Exit::Bank;
        body.to = text(ACCOUNT);
        body.payer = Owner::Institution(id("ins", 1));
    });
    let confirmed = borrower.confirm(&contract, &quote(1));
    let mut request = asks(instruction, vec![Evidence::Person(vec![confirmed])]);
    request.payee_statement = Some(cell.payee(1, ACCOUNT, "Abebe Bikila", proofs::Match::Exact));
    request
}

// Verifies: GRD-002, GRD-008.
#[test]
fn a_loan_is_paid_only_to_the_registered_account_of_who_has_accepted_it() {
    let (mut cell, ..) = ready();
    cell.books.cover.as_mut().unwrap().owner = Owner::Institution(id("ins", 1));
    cell.registers.destination = Some(Registered {
        id: "borrower".into(),
        to_hash: Hash::of(ACCOUNT.as_bytes()),
        owner: Owner::Party(party(1)),
        usable_from: before(noon(), DAY),
        cap_day: money(1_000_000),
    });
    assert!(cell.decide(&lent(&cell)).is_ok());
    let registered = cell.registers.destination.clone().unwrap();
    let refused = |cell: &mut Cell, change: fn(&mut Registered)| {
        let mut other = registered.clone();
        change(&mut other);
        cell.registers.destination = Some(other);
        cell.refusal(&lent(cell))
    };
    assert_eq!(
        refused(&mut cell, |d| d.owner = Owner::Party(party(2))),
        EvidenceInvalid
    );
    assert_eq!(
        refused(&mut cell, |d| d.owner = Owner::Institution(id("ins", 1))),
        NotOwner
    );
    assert_eq!(
        refused(&mut cell, |d| d.to_hash = Hash::of(b"other")),
        EvidenceInvalid
    );
    cell.registers.destination = None;
    assert_eq!(cell.refusal(&lent(&cell)), EvidenceInvalid);
}

/// One field of the instruction that the engine could change before it signs.
fn changed(body: &mut Instruction, field: u8, n: u64) {
    let acts = MovementType::ALL;
    let exits = Exit::ALL;
    let classes = ProofClass::ALL;
    let at = usize::try_from(n % 1000).unwrap();
    match field {
        0 => body.amount = Amount::new(1 + n % 10_000_000).unwrap(),
        1 => body.currency = Currency::read(["USD", "EUR", "KES"][at % 3]).unwrap(),
        2 => body.from = id("lac", n % 1000),
        3 => body.to = text(&format!("phone:+2519{:08}", n % 100_000_000)),
        4 => body.payer = Owner::Party(party(n % 1000)),
        5 => body.act = text(&acts[at % acts.len()].write()),
        6 => body.exit = exits[at % exits.len()],
        7 => body.class = classes[at % classes.len()],
        _ => (body.connector, body.op) = (None, None),
    }
}

/// Changes one letter of a text; nothing changes where it has none.
fn flipped(text: &str, at: usize, by: u8) -> String {
    let mut letters: Vec<char> = text.chars().collect();
    if let Some(place) = at.checked_rem(letters.len()) {
        let other = char::from(b'0' + by % 70);
        letters[place] = other;
    }
    letters.into_iter().collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    // Verifies: GRD-001, GRD-002, GRD-003.
    #[test]
    fn no_change_of_one_field_of_a_good_request_ends_in_a_permit(
        field in 0..9_u8,
        n in any::<u64>(),
        part in 0..8_u8,
        at in any::<usize>(),
        by in any::<u8>(),
    ) {
        let (cell, _, good) = ready();
        // A field of the instruction, signed anew by a hostile engine.
        let original = cell.instruction(|_| ());
        let unchanged = instruct(cell.now, 1);
        let mut body = unchanged.clone();
        changed(&mut body, field, n);
        let common = cell.engine.common(&id::<InstructionId>("itr", 1).write(), cell.now, body.not_after);
        if let Some(instruction) = cell.engine.try_sign(&common, &body).filter(|_| body != unchanged) {
            let request = PermitRequest { instruction, ..good.clone() };
            prop_assert!(cell.decide(&request).is_err(), "field {field} {n}");
        }
        // One letter or byte of the request as it travels.
        let mut request = good.clone();
        request.instruction = original;
        let mut same = false;
        match part {
            0 => {
                let other = flipped(&good.instruction, at, by);
                same = other == good.instruction;
                request.instruction = other;
            }
            1 => {
                let statement = good.payee_statement.clone().unwrap();
                let other = flipped(&statement, at, by);
                same = other == statement;
                request.payee_statement = Some(other);
            }
            _ => {
                let Some(Evidence::Person(confirmations)) = request.evidence.first_mut() else {
                    unreachable!()
                };
                let one = &mut confirmations[0];
                let bit = 1_u8 << (by % 8);
                match part {
                    2 => {
                        let other = flipped(&one.content, at, by);
                        same = other == one.content;
                        one.content = other;
                    }
                    3 => {
                        let other = flipped(&one.shown, at, by);
                        same = other == one.shown;
                        one.shown = other;
                    }
                    4 => one.signature.as_mut().unwrap()[at % 64] ^= bit,
                    5 => one.challenge = Hash::of(&at.to_be_bytes()),
                    6 => one.key = Some(Hash::of(&at.to_be_bytes())),
                    _ => one.method = ConfirmationMethod::Pin,
                }
            }
        }
        if !same {
            prop_assert!(cell.decide(&request).is_err(), "part {part} {at} {by}");
        }
    }
}
