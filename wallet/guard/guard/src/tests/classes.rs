// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Mandate, code, card, debit, origin and connected mode, each part of them wrong in turn.

use std::collections::{BTreeMap, BTreeSet};

use proofs::{
    Account, Amount, Binding, CardAsk, CardOnline, CardSeen, Channel, CodePurpose, Connector,
    Country, Currency, Date, DebitSeen, Destination, Exit, Hash, HoldSeen, InboundSeen,
    Instruction, Label, MandateId, Match, Money, MovementType, Owner, Payee, PayeeName, PayerCode,
    Payment, ProofClass, Rhythm, Seen, Step, Word as _, content,
};

use super::bench::{
    CONNECTOR, Cell, Phone, TO, asks, books, etb, id, money, name, noon, party, text,
};
use super::decision::{payment, quote};
use super::staff::ACCOUNT;
use crate::decision::facts::{DebitWill, Mandate, Registered};
use crate::decision::payee::Labelled;
use crate::decision::settle::Attempt;
use crate::policy::{Cap, CapKind, CapOf, CapValue, Policy};
use crate::refusal::GuardError::{
    self, AlreadyUsed, ClassNotAllowed, ContentDiffers, EvidenceInvalid, NotCovered, NotOwner,
};
use crate::request::{Evidence, PermitRequest};
use crate::table::Mode;
use crate::time::{DAY, HOUR, MINUTE, SECOND, after, before};

/// A statement of the connector with a reference of its own.
fn said(cell: &Cell, n: u64, reference: &str, seen: Seen) -> String {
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
        hand_over: agent
            .map(|(phone, amount)| Box::new(phone.confirm(&hand_over(amount), &quote(2)))),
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

fn debit_policy(cell: &mut Cell) {
    let cap = |kind, of| Cap {
        kind,
        of,
        value: CapValue::Amount(money(60_000)),
        reduced: CapValue::Amount(money(0)),
    };
    let mut content = cell.registers.policy.content.clone();
    content.caps.extend([
        cap(CapKind::Single, CapOf::Class(ProofClass::Debit)),
        cap(CapKind::DebitSingle, CapOf::All),
        cap(CapKind::DebitDay, CapOf::All),
    ]);
    cell.registers.policy = Policy {
        content,
        ..cell.registers.policy.clone()
    };
}

fn debit() -> Cell {
    let mut cell = Cell::new();
    debit_policy(&mut cell);
    cell.registers.destination = Some(Registered {
        id: "network".into(),
        to_hash: Hash::of(ACCOUNT.as_bytes()),
        owner: Owner::Institution(id("ins", 1)),
        usable_from: before(noon(), DAY),
        cap_day: money(1_000_000),
    });
    cell.registers.debits = Some(DebitWill {
        off: false,
        blocked: BTreeSet::new(),
        accounts: BTreeSet::from([Hash::of(b"account").write()]),
    });
    cell
}

fn charged(change: impl FnOnce(&mut DebitSeen)) -> Seen {
    let mut seen = DebitSeen {
        payee: text("Power"),
        payee_id_hash: Hash::of(b"payee"),
        mandate_ref: text("M1"),
        account_hash: Hash::of(b"account"),
        amount: Amount::new(50_000).unwrap(),
        currency: etb(),
        day: Date::new(2026, 12, 23).unwrap(),
    };
    change(&mut seen);
    Seen::Debit(seen)
}

fn debiting(cell: &Cell, seen: Seen) -> PermitRequest {
    let instruction = cell.instruction(|body| {
        body.class = ProofClass::Debit;
        body.act = text("network_debit");
        body.to = text(ACCOUNT);
    });
    let statement = said(cell, 1, "ref-1", seen);
    asks(instruction, vec![Evidence::Debit(statement)])
}

// Verifies: GRD-002, GRD-078.
#[test]
fn a_debit_needs_the_policy_and_the_will_of_the_person() {
    let cell = debit();
    assert!(cell.decide(&debiting(&cell, charged(|_| ()))).is_ok());
    let seen = |change: fn(&mut DebitSeen)| cell.refusal(&debiting(&cell, charged(change)));
    assert_eq!(seen(|d| d.amount = Amount::new(1).unwrap()), ContentDiffers);
    assert_eq!(
        seen(|d| d.currency = Currency::read("USD").unwrap()),
        ContentDiffers
    );
    assert_eq!(
        seen(|d| d.day = Date::new(2026, 12, 24).unwrap()),
        ContentDiffers
    );
    assert_eq!(seen(|d| d.account_hash = Hash::of(b"other")), NotOwner);
    let with = |change: fn(&mut Cell)| {
        let mut cell = debit();
        change(&mut cell);
        cell.refusal(&debiting(&cell, charged(|_| ())))
    };
    assert_eq!(with(|c| c.registers.debits = None), EvidenceInvalid);
    assert_eq!(
        with(|c| c.registers.debits.as_mut().unwrap().off = true),
        EvidenceInvalid
    );
    assert_eq!(
        with(|c| {
            let will = c.registers.debits.as_mut().unwrap();
            will.blocked.insert(Hash::of(b"payee").write());
        }),
        EvidenceInvalid
    );
    assert_eq!(
        with(|c| c.registers.destination.as_mut().unwrap().owner = Owner::Party(party(1))),
        EvidenceInvalid
    );
    // As delivered the class is off.
    assert_eq!(
        with(|c| c.registers.policy = super::bench::policy()),
        ClassNotAllowed
    );
}

const ORIGIN: &str = "origin:K7QM4T2X9PW";

/// The one statement of the original payment of 800.00.
fn original(cell: &Cell) -> String {
    let came = Seen::Inbound(InboundSeen {
        amount: Amount::new(80_000).unwrap(),
        currency: etb(),
        to: text("number:471930582684"),
        from_hash: Hash::of(b"sender"),
        network_time: before(noon(), DAY),
    });
    said(cell, 7, "K7QM4T2X9PW", came)
}

fn refund(cell: &Cell, phone: &Phone, movement: u64, amount: u64, origin: &str) -> PermitRequest {
    let mut facts = payment();
    facts.movement = MovementType::Refund;
    facts.amount = money(amount);
    facts.payee = Payee::new(Destination::read(ORIGIN).unwrap(), None).unwrap();
    facts.name = PayeeName::NotChecked(None);
    facts.charges = money(0);
    let instruction = cell.instruction_no(movement, |body| {
        body.act = text("refund");
        body.to = text(ORIGIN);
        body.amount = Amount::new(amount).unwrap();
    });
    let evidence = vec![
        Evidence::Person(vec![phone.confirm(&facts, &quote(movement))]),
        Evidence::Origin(origin.to_owned()),
    ];
    asks(instruction, evidence)
}

// Verifies: GRD-007, GRD-008.
#[test]
fn refunds_go_back_to_the_origin_and_never_above_the_original() {
    let mut cell = Cell::new();
    let phone = Phone::new(1);
    cell.enrol(&phone);
    let origin = original(&cell);
    let first = cell
        .decide(&refund(&cell, &phone, 1, 50_000, &origin))
        .unwrap();
    cell.remember(&first);
    assert_eq!(
        cell.refusal(&refund(&cell, &phone, 2, 30_001, &origin)),
        AlreadyUsed
    );
    assert!(
        cell.decide(&refund(&cell, &phone, 2, 30_000, &origin))
            .is_ok()
    );
    let mut alone = refund(&cell, &phone, 2, 1, &origin);
    alone.evidence.pop();
    assert_eq!(cell.refusal(&alone), ClassNotAllowed);
    let mut elsewhere = refund(&cell, &phone, 2, 30_000, &origin);
    elsewhere.instruction = cell.instruction_no(2, |body| {
        body.act = text("refund");
        body.amount = Amount::new(30_000).unwrap();
    });
    // No content can be written for a refund to another place than the origin.
    assert_eq!(cell.refusal(&elsewhere), EvidenceInvalid);
}

/// A cell of the connected mode, and the hold of the bank for movement 1.
fn connected(change: impl FnOnce(&mut HoldSeen)) -> (Cell, PermitRequest) {
    let mut cell = Cell::new();
    cell.home.mode = Mode::Connected;
    let phone = Phone::new(1);
    cell.enrol(&phone);
    let mut hold = HoldSeen {
        account: text(&id::<proofs::LedgerAccountId>("lac", 1).write()),
        movement: id("mov", 1),
        amount: Amount::new(50_500).unwrap(),
        currency: etb(),
        until: after(noon(), HOUR),
    };
    change(&mut hold);
    let confirmed = phone.confirm(&payment(), &quote(1));
    let mut request = asks(
        cell.instruction(|_| ()),
        vec![Evidence::Person(vec![confirmed])],
    );
    request.payee_statement = Some(cell.payee(1, TO, "Abebe Bikila", Match::Exact));
    request.hold_statement = Some(said(&cell, 9, "hold-1", Seen::Hold(hold)));
    (cell, request)
}

// Verifies: GRD-025, GRD-026.
#[test]
fn in_connected_mode_nothing_of_a_customer_leaves_without_the_hold() {
    let (cell, request) = connected(|_| ());
    assert!(cell.decide(&request).is_ok());
    let mut without = request.clone();
    without.hold_statement = None;
    assert_eq!(cell.refusal(&without), NotCovered);
    let refused = |change: fn(&mut HoldSeen)| {
        let (cell, request) = connected(change);
        cell.refusal(&request)
    };
    assert_eq!(
        refused(|h| h.amount = Amount::new(50_499).unwrap()),
        NotCovered
    );
    assert_eq!(refused(|h| h.until = noon()), NotCovered);
    assert_eq!(refused(|h| h.account = text("other")), EvidenceInvalid);
    assert_eq!(refused(|h| h.movement = id("mov", 2)), EvidenceInvalid);
    assert_eq!(
        refused(|h| h.currency = Currency::read("USD").unwrap()),
        EvidenceInvalid
    );
}

// Verifies: GRD-025.
#[test]
fn a_posting_follows_only_a_payment_that_is_not_dead() {
    let (mut cell, mut request) = connected(|_| ());
    let first = cell.decide(&request).unwrap();
    cell.registers.destination = Some(Registered {
        id: "collecting".into(),
        to_hash: Hash::of(ACCOUNT.as_bytes()),
        owner: Owner::Institution(id("ins", 1)),
        usable_from: before(noon(), DAY),
        cap_day: money(1_000_000),
    });
    request.instruction = cell.instruction_no(2, |body| {
        body.movement = proofs::Ordered::Movement(id("mov", 1));
        body.exit = Exit::Wallet;
        body.to = text(ACCOUNT);
    });
    // Without the first permit there is nothing to follow.
    assert_eq!(cell.refusal(&request), AlreadyUsed);
    let outside = Attempt {
        instruction: first.order.hash,
        permit: Some(Hash::of(b"permit")),
        posting: false,
        expires: after(noon(), MINUTE),
        amount: 50_000,
        currency: "ETB".into(),
        charges: 500,
        evidence: first.backed.evidence,
        dead: false,
    };
    cell.books = books(party(1));
    cell.books.attempts = vec![outside.clone()];
    let posted = cell.decide(&request).unwrap();
    assert!(!posted.grant.counts);
    cell.books.attempts = vec![Attempt {
        dead: true,
        ..outside.clone()
    }];
    assert_eq!(cell.refusal(&request), AlreadyUsed);
    cell.books.attempts = vec![Attempt {
        amount: 49_999,
        ..outside
    }];
    assert_eq!(cell.refusal(&request), GuardError::AlreadyUsed);
}
