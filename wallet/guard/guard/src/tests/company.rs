// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments of a company: approvers, containers and software, each part of them wrong in turn.

use std::collections::BTreeSet;

use proofs::{
    Algorithm, Amount, Binding, Channel, CompanyReference, ConfirmedFor, Currency, Draft, Hash,
    Instant, Instruction, Label, Line, Match, Owner, PaymentFile, ProofClass, Reference, Software,
    Word as _, content,
};

use super::bench::{Pair, Phone, TO, asks, books, etb, id, money, name, noon, party, text};
use super::cell::Cell;
use super::decision::{payment, quote};
use crate::canonical::{leaf, root};
use crate::decision::facts::{Approver, CompanyRule, CompanyStep, TechnicalUser};
use crate::refusal::GuardError::{self, AlreadyUsed, ContentDiffers, EvidenceInvalid};
use crate::request::{Evidence, Item, PermitRequest};
use crate::time::{DAY, HOUR, SECOND, after, before};

const COMPANY: u64 = 50;
const NAME: &str = "Selam Trading";

fn line(text: &str) -> Line {
    Line::read(text).unwrap()
}

/// A company with two approvers, of whom each payment up to 1,000.00 needs both.
fn company() -> (Cell, Phone, Phone) {
    let mut cell = Cell::new();
    let (one, two) = (Phone::new(1), Phone::new(2));
    cell.enrol(&one);
    cell.enrol(&two);
    cell.books = books(party(COMPANY));
    let approver = |phone: &Phone| Approver {
        party: phone.person.clone(),
        group: "finance".into(),
        keys: BTreeSet::from([phone.approval.thumbprint().write()]),
    };
    cell.registers.rule = Some(CompanyRule {
        party: party(COMPANY),
        name: line(NAME),
        version: 1,
        steps: vec![CompanyStep {
            up_to: money(100_000),
            group: "finance".into(),
            approvers: 2,
        }],
        approvers: vec![approver(&one), approver(&two)],
        technical_users: vec![TechnicalUser {
            id: "tech-1".into(),
            public_key: Pair::new(200).public,
            destinations: BTreeSet::from([Hash::of(TO.as_bytes()).write()]),
            daily: money(100_000),
        }],
    });
    (cell, one, two)
}

fn by_company(body: &mut Instruction) {
    body.class = ProofClass::Company;
    body.payer = Owner::Party(party(COMPANY));
}

fn approval(phones: &[&Phone], from: Option<&str>) -> Evidence {
    let mut facts = payment();
    facts.from = from.map(line);
    let facts = ConfirmedFor {
        facts,
        party: party(COMPANY),
    };
    Evidence::Company {
        confirmations: phones
            .iter()
            .map(|phone| phone.confirm(&facts, &quote(1)))
            .collect(),
        software: None,
        item: None,
    }
}

fn approved(cell: &Cell, evidence: Evidence) -> PermitRequest {
    let mut request = asks(cell.instruction(by_company), vec![evidence]);
    request.payee_statement = Some(cell.payee(1, TO, "Abebe Bikila", Match::Exact));
    request
}

// Verifies: GRD-002, GRD-004.
#[test]
fn a_company_pays_with_as_many_approvers_as_its_rule_asks_for() {
    let (mut cell, one, two) = company();
    let request = approved(&cell, approval(&[&one, &two], Some(NAME)));
    let decided = cell.decide(&request).unwrap();
    assert_eq!(decided.backed.uses.len(), 1);
    cell.remember(&decided);
    // The same approval for another movement.
    let mut again = request.clone();
    again.instruction = cell.instruction_no(2, by_company);
    assert_eq!(cell.refusal(&again), AlreadyUsed);
}

// Verifies: GRD-002, GRD-003.
#[test]
fn several_approvers_each_name_the_company_for_which_they_confirm() {
    let (cell, one, two) = company();
    let mut facts = payment();
    facts.from = Some(line(NAME));
    let given = |confirmations| Evidence::Company {
        confirmations,
        software: None,
        item: None,
    };
    let unnamed = [&one, &two].map(|phone| phone.confirm(&facts, &quote(1)));
    assert_eq!(
        cell.refusal(&approved(&cell, given(unnamed.to_vec()))),
        ContentDiffers
    );
    let other = ConfirmedFor {
        facts,
        party: party(COMPANY + 1),
    };
    let named = [&one, &two].map(|phone| phone.confirm(&other, &quote(1)));
    assert_eq!(
        cell.refusal(&approved(&cell, given(named.to_vec()))),
        ContentDiffers
    );
}

// Verifies: GRD-004.
#[test]
fn an_approval_of_a_company_with_one_part_wrong_is_refused() {
    let (cell, one, two) = company();
    let other = Phone::new(3);
    let refused = |evidence| cell.refusal(&approved(&cell, evidence));
    // Too few, the same person twice, a stranger.
    assert_eq!(refused(approval(&[&one], Some(NAME))), EvidenceInvalid);
    assert_eq!(
        refused(approval(&[&one, &one], Some(NAME))),
        EvidenceInvalid
    );
    assert_eq!(refused(approval(&[], Some(NAME))), EvidenceInvalid);
    assert!(matches!(
        refused(approval(&[&one, &other], Some(NAME))),
        GuardError::KeyUnknown
    ));
    // Confirmed for another company, or as a private payment.
    assert_eq!(
        refused(approval(&[&one, &two], Some("Other Trading"))),
        ContentDiffers
    );
    assert_eq!(refused(approval(&[&one, &two], None)), ContentDiffers);
    let good = || approval(&[&one, &two], Some(NAME));
    let with = |change: fn(&mut CompanyRule)| {
        let (mut cell, ..) = company();
        change(cell.registers.rule.as_mut().unwrap());
        cell.refusal(&approved(&cell, good()))
    };
    assert_eq!(with(|rule| rule.party = party(51)), EvidenceInvalid);
    assert_eq!(with(|rule| rule.steps[0].approvers = 3), EvidenceInvalid);
    assert_eq!(
        with(|rule| rule.steps[0].up_to = money(49_999)),
        EvidenceInvalid
    );
    assert_eq!(
        with(|rule| rule.steps[0].group = "board".into()),
        EvidenceInvalid
    );
    assert_eq!(with(|rule| rule.approvers[1].keys.clear()), EvidenceInvalid);
    assert_eq!(with(|rule| rule.approvers.truncate(1)), EvidenceInvalid);
    let mut request = approved(&cell, good());
    request.instruction = cell.instruction(|body| {
        by_company(body);
        body.amount = Amount::new(50_001).unwrap();
    });
    assert_eq!(cell.refusal(&request), ContentDiffers);
    let mut cell = cell;
    cell.registers.rule = None;
    assert_eq!(cell.refusal(&approved(&cell, good())), EvidenceInvalid);
}

/// Two items of a file and their tree.
fn file() -> (Vec<Item>, PaymentFile) {
    let item = |n: u32, amount: u64, to: &str| Item {
        n,
        amount: Amount::new(amount).unwrap(),
        currency: etb(),
        to: text(to),
        name: name("Abebe Bikila"),
        salt: [u8::try_from(n).unwrap(); 16],
        path: Vec::new(),
    };
    let mut items = vec![item(1, 50_000, TO), item(2, 30_000, "phone:+251911223345")];
    let leaves: Vec<Hash> = items.iter().map(|one| leaf(one).unwrap()).collect();
    items[0].path = vec![leaves[1]];
    items[1].path = vec![leaves[0]];
    let file = PaymentFile {
        count: 2,
        total: money(80_000),
        file: line("salaries"),
        root: root(leaves[0], 0, &items[0].path).unwrap(),
    };
    (items, file)
}

fn bulk(body: &mut Instruction) {
    by_company(body);
    body.act = text("bulk_payment");
}

fn container(phones: &[&Phone], file: &PaymentFile, item: Option<Item>) -> Evidence {
    let binding = Binding {
        reference: Reference::Container(id("blk", 1)),
        until: after(noon(), HOUR),
    };
    let facts = ConfirmedFor {
        facts: file.clone(),
        party: party(COMPANY),
    };
    let written = content(&facts, &binding, Channel::App)
        .unwrap()
        .write()
        .unwrap();
    Evidence::Company {
        confirmations: phones
            .iter()
            .map(|phone| phone.sign(written.clone()))
            .collect(),
        software: None,
        item,
    }
}

// Verifies: GRD-005.
#[test]
fn an_item_of_an_approved_container_is_paid_once() {
    let (mut cell, one, two) = company();
    let (items, file) = file();
    let evidence = container(&[&one, &two], &file, Some(items[0].clone()));
    let mut request = asks(cell.instruction(bulk), vec![evidence]);
    request.payee_statement = Some(cell.payee(1, TO, "Abebe Bikila", Match::Exact));
    let decided = cell.decide(&request).unwrap();
    cell.remember(&decided);
    let mut again = request.clone();
    again.instruction = cell.instruction_no(2, bulk);
    assert_eq!(cell.refusal(&again), AlreadyUsed);
}

// Verifies: GRD-005.
#[test]
fn a_container_with_one_part_wrong_is_refused() {
    let (mut cell, one, two) = company();
    let (items, file) = file();
    let item = items[0].clone();
    let with = |cell: &Cell, file: &PaymentFile, item: Option<Item>| {
        let evidence = container(&[&one, &two], file, item);
        let mut request = asks(cell.instruction(bulk), vec![evidence]);
        request.payee_statement = Some(cell.payee(1, TO, "Abebe Bikila", Match::Exact));
        cell.refusal(&request)
    };
    assert_eq!(with(&cell, &file, None), EvidenceInvalid);
    // The item of another payment of the file.
    assert_eq!(with(&cell, &file, Some(items[1].clone())), ContentDiffers);
    let mut wrong = item.clone();
    wrong.salt = [9; 16];
    assert_eq!(with(&cell, &file, Some(wrong)), EvidenceInvalid);
    let mut wrong = item.clone();
    wrong.path.clear();
    assert_eq!(with(&cell, &file, Some(wrong)), EvidenceInvalid);
    let mut wrong = item.clone();
    wrong.n = 2;
    assert_eq!(with(&cell, &file, Some(wrong)), EvidenceInvalid);
    let mut other = file.clone();
    other.total = proofs::Money::new(80_000, Currency::read("USD").unwrap()).unwrap();
    assert_eq!(with(&cell, &other, Some(item.clone())), ContentDiffers);
    // The name check knows the account as somebody else.
    let evidence = container(&[&one, &two], &file, Some(item.clone()));
    let mut request = asks(cell.instruction(bulk), vec![evidence]);
    request.payee_statement = Some(cell.payee(1, TO, "Sara Bekele", Match::Exact));
    assert_eq!(cell.refusal(&request), ContentDiffers);
    // A total above the step of the rule, although the item is small.
    cell.registers.rule.as_mut().unwrap().steps[0].up_to = money(60_000);
    assert_eq!(with(&cell, &file, Some(item)), EvidenceInvalid);
}

/// The statement of the software of the company.
fn software(now: Instant, change: impl FnOnce(&mut Software)) -> String {
    let key = Pair::new(200);
    let mut body = Software {
        from: Label::read("471930582684").unwrap(),
        to: proofs::Destination::read(TO).unwrap(),
        to_name: name("Supplier"),
        amount: Amount::new(50_000).unwrap(),
        currency: etb(),
        reference: CompanyReference::read("INV1").unwrap(),
    };
    change(&mut body);
    let cell: proofs::CellId = id("cel", 0);
    let from = before(now, SECOND);
    let common = proofs::Common {
        iss: text("tech-1"),
        aud: vec![text(&cell.write())],
        cell,
        env: proofs::Env::Test,
        iat: from,
        exp: after(from, HOUR),
        jti: text("018f4e2a-7b3c-4d5e-8f90-123456789abc"),
    };
    let kid = text(&key.thumbprint().write());
    let draft = Draft::new(Algorithm::Es256, &kid, &common, &body).unwrap();
    let signature = key.sign(draft.bytes());
    draft.sign(&signature).unwrap().as_str().to_owned()
}

fn by_software(statement: String) -> Evidence {
    Evidence::Company {
        confirmations: Vec::new(),
        software: Some(statement),
        item: None,
    }
}

// Verifies: GRD-004.
#[test]
fn software_pays_to_a_confirmed_destination_within_its_day() {
    let (mut cell, one, two) = company();
    let good = software(cell.now, |_| ());
    let request = asks(
        cell.instruction(by_company),
        vec![by_software(good.clone())],
    );
    let decided = cell.decide(&request).unwrap();
    cell.remember(&decided);
    // The same statement for another movement.
    let mut again = request.clone();
    again.instruction = cell.instruction_no(2, by_company);
    assert_eq!(cell.refusal(&again), AlreadyUsed);
    cell.books = books(party(COMPANY));
    let refused =
        |cell: &Cell, evidence| cell.refusal(&asks(cell.instruction(by_company), vec![evidence]));
    let other = |change: fn(&mut Software)| by_software(software(cell.now, change));
    assert_eq!(
        refused(
            &cell,
            other(|body| body.amount = Amount::new(50_001).unwrap())
        ),
        ContentDiffers
    );
    assert_eq!(
        refused(
            &cell,
            other(|body| body.currency = Currency::read("USD").unwrap())
        ),
        ContentDiffers
    );
    let mut with_people = by_software(good.clone());
    if let Evidence::Company { confirmations, .. } = &mut with_people
        && let Evidence::Company {
            confirmations: more,
            ..
        } = approval(&[&one, &two], Some(NAME))
    {
        *confirmations = more;
    }
    assert_eq!(refused(&cell, with_people), EvidenceInvalid);
    // No container is paid by one statement of software.
    let request = asks(cell.instruction(bulk), vec![by_software(good)]);
    assert_eq!(cell.refusal(&request), EvidenceInvalid);
    let with = |change: fn(&mut TechnicalUser)| {
        let (mut cell, ..) = company();
        change(&mut cell.registers.rule.as_mut().unwrap().technical_users[0]);
        refused(&cell, by_software(software(cell.now, |_| ())))
    };
    assert_eq!(with(|user| user.destinations.clear()), EvidenceInvalid);
    assert_eq!(with(|user| user.id = "tech-2".into()), EvidenceInvalid);
    assert_eq!(
        with(|user| user.public_key = Pair::new(201).public),
        EvidenceInvalid
    );
    assert_eq!(
        with(|user| user.daily = money(49_999)),
        GuardError::CapReached { again: None }
    );
    cell.now = after(noon(), DAY);
    cell.books.heard = None;
    let fresh = by_software(software(cell.now, |_| ()));
    assert_eq!(refused(&cell, fresh), GuardError::Stopped);
}
