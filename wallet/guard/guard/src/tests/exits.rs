// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Debit, origin and connected mode, each part of them wrong in turn.

use std::collections::BTreeSet;

use proofs::{
    Amount, Currency, Date, DebitSeen, Destination, Exit, Hash, HoldSeen, InboundSeen, Match,
    MovementType, Owner, Payee, PayeeName, ProofClass, Seen, Word as _,
};

use super::bench::{Cell, Phone, TO, asks, books, etb, id, money, noon, party, text};
use super::decision::{payment, quote};
use super::staff::ACCOUNT;
use crate::decision::facts::{DebitWill, Registered};
use crate::decision::settle::Attempt;
use crate::policy::{Cap, CapKind, CapOf, CapValue, Policy};
use crate::refusal::GuardError::{
    self, AlreadyUsed, ClassNotAllowed, ContentDiffers, EvidenceInvalid, NotCovered, NotOwner,
};
use crate::request::{Evidence, PermitRequest};
use crate::table::Mode;
use crate::time::{DAY, HOUR, MINUTE, after, before};

use super::classes::said;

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
