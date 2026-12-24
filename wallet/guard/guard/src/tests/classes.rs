// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Mandate, code and card, each part of them wrong in turn.

use std::collections::{BTreeMap, BTreeSet};

use proofs::{
    Account, Amount, Binding, CardAsk, CardOnline, CardSeen, Channel, CodePurpose, ConfirmedFor,
    Connector, Country, Currency, Date, Destination, Exit, Hash, Instruction, Label, MandateId,
    Money, MovementType, Payee, PayeeName, PayerCode, Payment, ProofClass, Rhythm, Seen, Step,
    Word as _, content,
};

use super::bench::{CONNECTOR, Cell, Phone, TO, asks, etb, id, money, name, noon, party, text};
use super::decision::quote;
use crate::decision::facts::Mandate;
use crate::decision::payee::Labelled;
use crate::refusal::GuardError::{
    AlreadyUsed, ClassNotAllowed, ContentDiffers, EvidenceInvalid, NotOwner,
};
use crate::request::{Evidence, PermitRequest};
use crate::time::{HOUR, SECOND, after, before};

/// A statement of the connector with a reference of its own.
pub(crate) fn said(cell: &Cell, n: u64, reference: &str, seen: Seen) -> String {
    let body = Connector {
        connector: text(CONNECTOR),
        external_ref: text(reference),
        raw_hash: Hash::of(&n.to_be_bytes()),
        seen,
    };
    let from = before(cell.now, SECOND);
    let common = cell
        .connector
        .common(&format!("said-{n}"), from, after(from, HOUR));
    cell.connector.sign(&common, &body)
}

fn mandate() -> (Cell, PermitRequest) {
    let mut cell = Cell::new();
    cell.registers.mandate = Some(Mandate {
        id: id("mnd", 1),
        party: party(1),
        to_hash: Hash::of(TO.as_bytes()),
        most: money(60_000),
        rhythm: Rhythm::Monthly,
        times: Some(3),
        ends_on: None,
        evidence: Hash::of(b"entered"),
        ended: false,
    });
    let request = execution(&cell, 1, 1);
    (cell, request)
}

fn by_mandate(body: &mut Instruction) {
    body.class = ProofClass::Mandate;
}

fn execution(cell: &Cell, movement: u64, number: u32) -> PermitRequest {
    let evidence = Evidence::Mandate {
        id: id::<MandateId>("mnd", 1),
        execution: number,
    };
    asks(cell.instruction_no(movement, by_mandate), vec![evidence])
}

// Verifies: GRD-002, GRD-006.
#[test]
fn a_mandate_pays_once_in_each_period_and_number() {
    let (mut cell, request) = mandate();
    let decided = cell.decide(&request).unwrap();
    cell.remember(&decided);
    // The same number again, and another number in the same month.
    assert_eq!(cell.refusal(&execution(&cell, 2, 1)), AlreadyUsed);
    assert_eq!(cell.refusal(&execution(&cell, 2, 2)), AlreadyUsed);
    assert_eq!(cell.refusal(&execution(&cell, 2, 0)), EvidenceInvalid);
    assert_eq!(cell.refusal(&execution(&cell, 2, 4)), EvidenceInvalid);
}

// Verifies: GRD-006.
#[test]
fn a_mandate_with_one_part_wrong_is_refused() {
    let with = |change: fn(&mut Mandate)| {
        let (mut cell, request) = mandate();
        change(cell.registers.mandate.as_mut().unwrap());
        cell.refusal(&request)
    };
    assert_eq!(with(|m| m.id = id("mnd", 2)), EvidenceInvalid);
    assert_eq!(with(|m| m.party = party(2)), EvidenceInvalid);
    assert_eq!(with(|m| m.ended = true), EvidenceInvalid);
    assert_eq!(
        with(|m| m.ends_on = Some(Date::new(2026, 12, 22).unwrap())),
        EvidenceInvalid
    );
    assert_eq!(with(|m| m.to_hash = Hash::of(b"other")), ContentDiffers);
    assert_eq!(with(|m| m.most = money(49_999)), ContentDiffers);
    assert_eq!(
        with(|m| m.most = Money::new(60_000, Currency::read("USD").unwrap()).unwrap()),
        ContentDiffers
    );
    let (mut cell, request) = mandate();
    cell.registers.mandate = None;
    assert_eq!(cell.refusal(&request), EvidenceInvalid);
}

const OUTLET: &str = "agent:agt_01jv0000000000000000000001";

/// Person 1 has made a code for cash, and person 2 works at the outlet.
fn code() -> (Cell, Phone, Phone) {
    let mut cell = Cell::new();
    let (payer, agent) = (Phone::new(1), Phone::new(2));
    cell.enrol(&payer);
    cell.enrol(&agent);
    cell.registers.labels.insert(
        "agt_01jv0000000000000000000001".into(),
        Labelled {
            persons: BTreeSet::from([party(2).write()]),
            label: Label::read("4711").unwrap(),
        },
    );
    (cell, payer, agent)
}

fn cash(body: &mut Instruction) {
    body.class = ProofClass::Code;
    body.act = text("cash_out");
    body.exit = Exit::Cash;
    body.to = text(OUTLET);
    (body.connector, body.op) = (None, None);
}

fn hand_over(amount: u64) -> Payment {
    Payment {
        movement: MovementType::CashOut,
        step: Step::HandOver,
        amount: money(amount),
        payee: Payee::new(
            Destination::read(OUTLET).unwrap(),
            Some(Label::read("4711").unwrap()),
        )
        .unwrap(),
        name: PayeeName::Confirmed(name("Corner Shop")),
        charges: money(0),
        exchange: None,
        date: None,
        from: None,
    }
}

fn approval(n: u64) -> Binding {
    Binding {
        reference: proofs::Reference::Approval(id::<proofs::ApprovalId>("apr", n)),
        until: after(noon(), HOUR),
    }
}

fn cashing(
    cell: &Cell,
    (payer, most): (&Phone, u64),
    agent: Option<(&Phone, u64)>,
) -> PermitRequest {
    let made = PayerCode {
        purpose: CodePurpose::CashOut,
        most: money(most),
        only: None,
    };
    let evidence = Evidence::Code {
        code: Box::new(payer.confirm(&made, &approval(1))),
        hand_over: agent.map(|(phone, amount)| {
            let facts = ConfirmedFor {
                facts: hand_over(amount),
                party: payer.person.clone(),
            };
            Box::new(phone.confirm(&facts, &quote(2)))
        }),
    };
    asks(cell.instruction(cash), vec![evidence])
}

// Verifies: GRD-002.
#[test]
fn a_code_pays_cash_with_the_word_of_the_outlet_and_only_once() {
    let (mut cell, payer, agent) = code();
    let request = cashing(&cell, (&payer, 60_000), Some((&agent, 50_000)));
    let decided = cell.decide(&request).unwrap();
    assert_eq!(decided.backed.uses.len(), 2);
    cell.remember(&decided);
    let mut again = request.clone();
    again.instruction = cell.instruction_no(2, cash);
    assert_eq!(cell.refusal(&again), AlreadyUsed);
}

// Verifies: GRD-002.
#[test]
fn a_code_with_one_part_wrong_is_refused() {
    let (mut cell, payer, agent) = code();
    let stranger = Phone::new(3);
    cell.enrol(&stranger);
    let refused = |cell: &Cell, most, by: Option<(&Phone, u64)>| {
        cell.refusal(&cashing(cell, (&payer, most), by))
    };
    assert_eq!(refused(&cell, 60_000, None), EvidenceInvalid);
    // A code carries one proof: from the amount of two proofs it cannot pay.
    let amounts = cell.registers.policy.content.two_proofs_from.clone();
    cell.registers.policy.content.two_proofs_from.clear();
    assert_eq!(
        refused(&cell, 60_000, Some((&agent, 50_000))),
        EvidenceInvalid
    );
    cell.registers.policy.content.two_proofs_from = amounts;
    assert_eq!(
        refused(&cell, 49_999, Some((&agent, 50_000))),
        ContentDiffers
    );
    assert_eq!(
        refused(&cell, 60_000, Some((&agent, 50_001))),
        ContentDiffers
    );
    // The payer as their own agent, and somebody who is not of this outlet.
    assert_eq!(
        refused(&cell, 60_000, Some((&payer, 50_000))),
        EvidenceInvalid
    );
    assert_eq!(
        refused(&cell, 60_000, Some((&stranger, 50_000))),
        EvidenceInvalid
    );
    // The code of another person.
    let theirs = cashing(&cell, (&stranger, 60_000), Some((&agent, 50_000)));
    assert_eq!(cell.refusal(&theirs), EvidenceInvalid);
    // Nobody knows who works there.
    cell.registers
        .labels
        .values_mut()
        .for_each(|one| one.persons.clear());
    assert_eq!(
        refused(&cell, 60_000, Some((&agent, 50_000))),
        EvidenceInvalid
    );
    cell.registers.labels = BTreeMap::new();
    assert_eq!(
        refused(&cell, 60_000, Some((&agent, 50_000))),
        EvidenceInvalid
    );
}

const CARD: &str = "card:CRD1";

fn card() -> Cell {
    let mut cell = Cell::new();
    cell.registers.labels.insert(
        CARD.into(),
        Labelled {
            persons: BTreeSet::from([party(1).write()]),
            label: Label::read("4711").unwrap(),
        },
    );
    cell
}

fn asked(change: impl FnOnce(&mut CardSeen)) -> Seen {
    let mut seen = CardSeen {
        asks: CardAsk::Payment,
        card: text("CRD1"),
        amount: Amount::new(50_000).unwrap(),
        currency: etb(),
        merchant_code: text("5411"),
        merchant_hash: Hash::of(b"Shop"),
        entry: text("chip"),
    };
    change(&mut seen);
    Seen::Card(seen)
}

fn by_card(body: &mut Instruction) {
    body.class = ProofClass::Card;
    body.act = text("card_payment");
    body.exit = Exit::Card;
    body.to = text(CARD);
}

// Verifies: GRD-002.
#[test]
fn a_card_payment_needs_the_statement_for_exactly_this_payment() {
    let mut cell = card();
    let statement = said(&cell, 1, "ref-1", asked(|_| ()));
    let request = asks(cell.instruction(by_card), vec![Evidence::Card(statement)]);
    let decided = cell.decide(&request).unwrap();
    cell.remember(&decided);
    let mut again = request.clone();
    again.instruction = cell.instruction_no(2, by_card);
    assert_eq!(cell.refusal(&again), AlreadyUsed);
    let refused = |change: fn(&mut CardSeen)| {
        let cell = card();
        let statement = said(&cell, 1, "ref-1", asked(change));
        cell.refusal(&asks(
            cell.instruction(by_card),
            vec![Evidence::Card(statement)],
        ))
    };
    assert_eq!(
        refused(|c| c.amount = Amount::new(1).unwrap()),
        ContentDiffers
    );
    assert_eq!(
        refused(|c| c.currency = Currency::read("USD").unwrap()),
        ContentDiffers
    );
    assert_eq!(refused(|c| c.card = text("CRD2")), EvidenceInvalid);
    assert_eq!(refused(|c| c.asks = CardAsk::Approval), EvidenceInvalid);
    let mut cell = card();
    let statement = said(&cell, 1, "ref-1", asked(|_| ()));
    let request = |cell: &Cell, to: &str| {
        let instruction = cell.instruction(|body| {
            by_card(body);
            body.to = text(to);
        });
        asks(instruction, vec![Evidence::Card(statement.clone())])
    };
    assert_eq!(cell.refusal(&request(&cell, "card:CRD2")), ContentDiffers);
    for persons in [BTreeSet::from([party(2).write()]), BTreeSet::new()] {
        cell.registers
            .labels
            .values_mut()
            .for_each(|one| one.persons = persons.clone());
        assert_eq!(cell.refusal(&request(&cell, CARD)), NotOwner);
    }
}

// Verifies: GRD-002, GRD-008.
#[test]
fn an_online_approval_compares_card_and_shop() {
    let mut cell = card();
    let phone = Phone::new(1);
    cell.enrol(&phone);
    let approval = id::<proofs::ApprovalId>("apr", 1);
    let binding = Binding {
        reference: proofs::Reference::Approval(approval.clone()),
        until: after(noon(), HOUR),
    };
    let shown = |shop: &str| CardOnline {
        card: Account::card(&Label::read("4711").unwrap()).unwrap(),
        amount: money(50_000),
        shop: name(shop),
        country: Country::read("et").unwrap(),
        total: None,
    };
    let request = |cell: &Cell, shop: &str| {
        let confirmed = content(&shown(shop), &binding, Channel::App).unwrap();
        let instruction = cell.instruction(|body| {
            by_card(body);
            body.class = ProofClass::Person;
            body.act = text("online_approval");
            body.movement = proofs::Ordered::OnlineApproval(approval.clone());
        });
        let statement = said(cell, 1, "ref-1", asked(|c| c.asks = CardAsk::Approval));
        let evidence = vec![
            Evidence::Person(vec![phone.sign(confirmed.write().unwrap())]),
            Evidence::Card(statement),
        ];
        asks(instruction, evidence)
    };
    assert!(cell.decide(&request(&cell, "Shop")).is_ok());
    assert_eq!(cell.refusal(&request(&cell, "Other")), ContentDiffers);
    let mut alone = request(&cell, "Shop");
    alone.evidence.pop();
    assert_eq!(cell.refusal(&alone), ClassNotAllowed);
    cell.registers.labels.clear();
    assert_eq!(cell.refusal(&request(&cell, "Shop")), EvidenceInvalid);
}
