// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The findings of the independent review in `wallet/test/reviews/w1-09.json`. Each test states
//! the rule and fails while the finding is open. Run them with `cargo test findings -- --ignored`.

use std::collections::BTreeSet;

use proofs::{
    Account, Amount, Binding, CardAsk, CardOnline, CardSeen, Channel, ConfirmedFor, Connector,
    Country, Currency, Effect, Exit, Gate, GateResult, Hash, HoldSeen, Instruction, Label, Line,
    LoanAccept, Match, Money, Ordered, OutcomeSeen, Owner, PaymentFile, ProofClass, Reference,
    Restriction, Scope, Seen, SeenResult, SignedBytes, StaffContent, StaffKind, Word as _, content,
};

use super::bench::{Cell, Peer, Phone, TO, asks, books, etb, id, money, name, noon, party, text};
use super::classes::said;
use super::decision::{payment, quote, ready};
use super::staff::{ACCOUNT, CONSOLE, PORTAL, assigned, credential, signed};
use crate::canonical::{leaf, root};
use crate::decision::facts::{Approver, CompanyRule, CompanyStep, Registered};
use crate::decision::payee::Labelled;
use crate::decision::settle::Attempt;
use crate::decision::stops::Held;
use crate::refusal::GuardError::{AlreadyUsed, NotCovered, Stopped};
use crate::request::{ConfirmationMethod, EndedAttempt, Evidence, Item};
use crate::table::Mode;
use crate::time::{DAY, HOUR, MINUTE, SECOND, after, before};

#[path = "findings/stored.rs"]
mod stored;

const COMPANY: u64 = 50;

fn line(text: &str) -> Line {
    Line::read(text).unwrap()
}

fn registered(owner: Owner) -> Registered {
    Registered {
        id: "destination-1".into(),
        to_hash: Hash::of(ACCOUNT.as_bytes()),
        owner,
        usable_from: before(noon(), DAY),
        cap_day: money(100_000_000),
    }
}

/// A company of which persons 1 and 2 are approvers, and so many of them are needed.
fn company(number: u64, approvers: u32) -> (Cell, Phone, Phone) {
    let mut cell = Cell::new();
    let (one, two) = (Phone::new(1), Phone::new(2));
    cell.enrol(&one);
    cell.enrol(&two);
    cell.books = books(party(number));
    let approver = |phone: &Phone| Approver {
        party: phone.person.clone(),
        group: "finance".into(),
        keys: BTreeSet::from([phone.approval.thumbprint().write()]),
    };
    cell.registers.rule = Some(CompanyRule {
        party: party(number),
        name: line(&format!("Company {number}")),
        version: 1,
        steps: vec![CompanyStep {
            up_to: money(100_000),
            group: "finance".into(),
            approvers,
        }],
        approvers: vec![approver(&one), approver(&two)],
        technical_users: Vec::new(),
    });
    (cell, one, two)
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

/// The file, approved by person 1 alone. The content has no place that names the company.
fn approved_file(phone: &Phone, item: &Item, file: &PaymentFile) -> Vec<Evidence> {
    let binding = Binding {
        reference: Reference::Container(id("blk", 1)),
        until: after(noon(), HOUR),
    };
    let written = content(file, &binding, Channel::App).unwrap();
    vec![Evidence::Company {
        confirmations: vec![phone.sign(written.write().unwrap())],
        software: None,
        item: Some(item.clone()),
    }]
}

/// The file, approved by person 1 alone for the company that pays.
fn approved_for(phone: &Phone, item: &Item, file: &PaymentFile) -> Vec<Evidence> {
    let binding = Binding {
        reference: Reference::Container(id("blk", 1)),
        until: after(noon(), HOUR),
    };
    let named = ConfirmedFor {
        facts: file.clone(),
        party: party(COMPANY),
    };
    let written = content(&named, &binding, Channel::App).unwrap();
    vec![Evidence::Company {
        confirmations: vec![phone.sign(written.write().unwrap())],
        software: None,
        item: Some(item.clone()),
    }]
}

/// The instruction for one item of the file, always of movement 1.
fn pays(item: &Item, company: u64) -> impl FnOnce(&mut Instruction) {
    let (amount, to) = (item.amount, item.to.clone());
    move |body| {
        body.class = ProofClass::Company;
        body.payer = Owner::Party(party(company));
        body.act = text("bulk_payment");
        body.movement = Ordered::Movement(id("mov", 1));
        body.amount = amount;
        body.to = to;
    }
}

// Verifies: GRD-001, GRD-002, GRD-020.
#[test]
fn a_loan_is_never_paid_with_the_money_of_another_customer() {
    let mut cell = Cell::new();
    let (borrower, victim) = (Phone::new(1), party(9));
    cell.enrol(&borrower);
    // The account of the victim, truly proven by the watch.
    cell.books = books(victim.clone());
    cell.registers.destination = Some(registered(Owner::Party(party(1))));
    let contract = LoanAccept {
        amount: money(50_000),
        total: money(55_000),
        last_day: proofs::Date::new(2027, 6, 1).unwrap(),
        contract: Hash::of(b"contract"),
    };
    let confirmed = borrower.confirm(&contract, &quote(1));
    let instruction = cell.instruction(|body| {
        body.act = text("loan_disbursement");
        body.exit = Exit::Bank;
        body.to = text(ACCOUNT);
        body.payer = Owner::Party(victim);
    });
    let request = asks(instruction, vec![Evidence::Person(vec![confirmed])]);
    assert!(cell.decide(&request).is_err(), "the victim pays the loan");
}

fn staffed() -> Cell {
    let mut cell = Cell::new();
    let institution = Owner::Institution(id("ins", 1));
    cell.registers.destination = Some(registered(institution));
    cell.registers.staff.credentials = (1..=2).map(credential).collect();
    cell.registers.staff.assigned = vec![
        assigned(1, "wallet.settlement.prepare"),
        assigned(2, "wallet.settlement.approve"),
    ];
    cell
}

fn batch(reference: &str, digest: Hash) -> StaffContent {
    StaffContent {
        kind: StaffKind::Batch,
        op: text("settlement.ApproveBatch"),
        reference: text(reference),
        digest,
        effect: Effect::Neutral,
        amount: Some(Amount::new(50_000).unwrap()),
        currency: Some(etb()),
        to: Some(text(&Hash::of(ACCOUNT.as_bytes()).write())),
        not_before: before(noon(), HOUR),
        expires: after(noon(), HOUR),
    }
}

fn by_staff(content: &StaffContent, item: Option<Item>) -> Vec<Evidence> {
    vec![Evidence::Staff {
        signatures: vec![signed(1, content, PORTAL), signed(2, content, CONSOLE)],
        item,
    }]
}

fn ordered(act: &'static str, payer: Owner) -> impl FnOnce(&mut Instruction) {
    move |body| {
        body.act = text(act);
        body.exit = Exit::Settlement;
        body.class = ProofClass::Staff;
        body.to = text(ACCOUNT);
        body.payer = payer;
    }
}

// Verifies: GRD-001, GRD-002, GRD-020.
#[test]
fn what_staff_have_signed_for_the_institution_is_never_paid_by_a_customer() {
    let cell = staffed();
    let withdraw = |payer| cell.instruction(ordered("income_withdrawal", payer));
    // Staff have seen a withdrawal of the income of the institution.
    let mut desk = crate::home::Desk::new(&cell.home, cell.now);
    let own = withdraw(Owner::Institution(id("ins", 1)));
    let order = crate::decision::order::open(&mut desk, &own).unwrap();
    let complete = crate::decision::staffed::complete(&order).unwrap();
    let content = batch(&order.movement, Hash::of(complete.as_bytes()));
    // The engine names a customer and an account of this customer instead.
    let request = asks(withdraw(Owner::Party(party(1))), by_staff(&content, None));
    assert!(cell.decide(&request).is_err(), "customer 1 pays");
}

// Verifies: GRD-002, GRD-003, GRD-020.
#[test]
fn a_file_that_one_person_approved_for_one_company_is_not_paid_by_another() {
    let (items, file) = file();
    let paid = |number| {
        let (cell, one, _) = company(number, 1);
        let evidence = approved_file(&one, &items[0], &file);
        let instruction = cell.instruction(pays(&items[0], number));
        cell.decide(&asks(instruction, evidence)).is_ok()
    };
    let (first, second) = (paid(COMPANY), paid(COMPANY + 1));
    assert!(!(first && second), "the same bytes pay for both companies");
}

// Verifies: GRD-001, GRD-002.
#[test]
fn the_word_of_a_part_that_the_watch_has_stopped_counts_no_more() {
    let (mut cell, phone, mut request) = ready();
    let mut confirmation = phone.confirm(&payment(), &quote(1));
    let (written, shown) = (&confirmation.content, &confirmation.shown);
    let bytes = SignedBytes::new(&cell.home.cell, written.as_bytes(), shown.as_bytes());
    confirmation.method = ConfirmationMethod::Pin;
    confirmation.signature = Some(phone.device.sign(bytes.as_bytes()));
    confirmation.key = Some(phone.device.thumbprint());
    confirmation.pin_proof = Some(cell.pin(1, &phone.person, bytes.hash(), |_| ()));
    request.evidence = vec![Evidence::Person(vec![confirmation])];
    assert!(cell.decide(&request).is_ok());
    cell.registers.stops.held.push(Held {
        scope: Scope::Part(text("pin")),
        restriction: Restriction::Stop,
        until: None,
    });
    assert_eq!(cell.decide(&request).err(), Some(Stopped));
}

fn stop_of(person: &Phone) -> Held {
    Held {
        scope: Scope::Party(person.person.clone()),
        restriction: Restriction::Stop,
        until: None,
    }
}

// Verifies: GRD-015.
#[test]
fn the_word_of_a_stopped_person_counts_for_no_company() {
    let (mut cell, one, two) = company(COMPANY, 2);
    let mut facts = payment();
    facts.from = Some(line("Company 50"));
    let facts = ConfirmedFor {
        facts,
        party: party(COMPANY),
    };
    let evidence = Evidence::Company {
        confirmations: [&one, &two]
            .map(|phone| phone.confirm(&facts, &quote(1)))
            .to_vec(),
        software: None,
        item: None,
    };
    let instruction = cell.instruction(|body| {
        body.class = ProofClass::Company;
        body.payer = Owner::Party(party(COMPANY));
    });
    let mut request = asks(instruction, vec![evidence]);
    request.payee_statement = Some(cell.payee(1, TO, "Abebe Bikila", Match::Exact));
    cell.registers.stops.held = vec![stop_of(&one)];
    assert_eq!(cell.refusal(&request), Stopped);
    cell.registers.stops.held = vec![stop_of(&two)];
    let second = cell.decide(&request).err();

    let (mut cell, one, _) = company(COMPANY, 1);
    let (items, file) = file();
    let evidence = approved_file(&one, &items[0], &file);
    let request = asks(cell.instruction(pays(&items[0], COMPANY)), evidence);
    cell.registers.stops.held = vec![stop_of(&one)];
    let of_a_file = cell.decide(&request).err();
    assert_eq!((second, of_a_file), (Some(Stopped), Some(Stopped)));
}

// Verifies: GRD-002, GRD-009.
#[test]
fn a_list_that_staff_signed_for_one_work_pays_for_no_other() {
    let item = Item {
        n: 1,
        amount: Amount::new(50_000).unwrap(),
        currency: etb(),
        to: text(ACCOUNT),
        name: name("Abebe Bikila"),
        salt: [1; 16],
        path: Vec::new(),
    };
    let list = batch("batch-1", leaf(&item).unwrap());
    let paid = |act| {
        let mut cell = staffed();
        let institution = Owner::Institution(id("ins", 1));
        cell.books.cover.as_mut().unwrap().owner = institution.clone();
        let instruction = cell.instruction(ordered(act, institution));
        let evidence = by_staff(&list, Some(item.clone()));
        cell.decide(&asks(instruction, evidence)).is_ok()
    };
    let paid = ["income_withdrawal", "network_cost", "network_settlement"].map(paid);
    let accepted = paid.iter().filter(|one| **one).count();
    assert!(accepted <= 1, "one list was good for {accepted} works");
}

// Verifies: GRD-006.
#[test]
fn only_the_connector_of_the_first_attempt_says_that_it_is_dead() {
    let (mut cell, _, request) = ready();
    let (other, gate) = (Peer::new("other", 20), Peer::new("other-gate", 21));
    let home = &mut cell.home;
    home.connectors
        .insert("network-two".into(), other.part::<Connector>());
    home.gates.insert("network-two".into(), gate.part::<Gate>());
    let decided = cell.decide(&request).unwrap();
    cell.remember(&decided);
    let permit = Hash::of(b"permit");
    cell.books.attempts.push(Attempt {
        instruction: decided.order.hash,
        permit: Some(permit),
        posting: false,
        expires: noon(),
        amount: 50_000,
        currency: "ETB".into(),
        charges: 500,
        evidence: decided.backed.evidence,
        dead: false,
    });
    let from = before(noon(), SECOND);
    let outcome = Connector {
        connector: text("network-two"),
        external_ref: text("ref-9"),
        raw_hash: Hash::of(b"raw"),
        seen: Seen::Outcome(OutcomeSeen {
            instruction: decided.order.hash,
            permit,
            result: SeenResult::NotExecuted,
            network_time: from,
        }),
    };
    let sent = Gate {
        result: GateResult::NoAnswer,
        instruction: decided.order.hash,
        permit,
        request_hash: Hash::of(b"request"),
        sent_at: before(noon(), MINUTE),
    };
    let until = after(from, HOUR);
    let mut next = request.clone();
    next.instruction = cell.instruction_no(2, |body| {
        body.movement = Ordered::Movement(id("mov", 1));
    });
    next.ended_attempt = Some(EndedAttempt {
        outcome_statement: other.sign(&other.common("seen-9", from, until), &outcome),
        gate_statement: gate.sign(&gate.common("gate-9", from, until), &sent),
    });
    assert_eq!(cell.decide(&next).err(), Some(AlreadyUsed));
}

// Verifies: GRD-020, GRD-026.
#[test]
fn one_hold_never_covers_more_than_the_bank_has_reserved() {
    let (mut cell, one, _) = company(COMPANY, 1);
    cell.home.mode = Mode::Connected;
    let (items, file) = file();
    let ask = |cell: &Cell, n: u64, item: &Item| {
        let instruction = cell.instruction_no(n, pays(item, COMPANY));
        let mut request = asks(instruction, approved_for(&one, item, &file));
        let to = item.to.as_str();
        request.payee_statement = Some(cell.payee(n, to, "Abebe Bikila", Match::Exact));
        // The connector repeats the one hold of this movement under a new number.
        let hold = HoldSeen {
            account: text(&id::<proofs::LedgerAccountId>("lac", 1).write()),
            movement: id("mov", 1),
            amount: Amount::new(50_000).unwrap(),
            currency: etb(),
            until: after(noon(), HOUR),
        };
        request.hold_statement = Some(said(cell, 20 + n, "hold-1", Seen::Hold(hold)));
        request
    };
    let first = cell.decide(&ask(&cell, 1, &items[0])).unwrap();
    cell.remember(&first);
    let second = cell.decide(&ask(&cell, 2, &items[1])).err();
    assert_eq!(
        second,
        Some(NotCovered),
        "800.00 left with a hold of 500.00"
    );
}

// Verifies: GRD-007.
#[test]
fn an_item_of_a_file_does_not_leave_with_a_name_that_nobody_has_confirmed() {
    let (cell, one, _) = company(COMPANY, 1);
    let (items, file) = file();
    let evidence = approved_for(&one, &items[0], &file);
    let instruction = cell.instruction(pays(&items[0], COMPANY));
    let mut request = asks(instruction, evidence);
    let unchecked = cell.decide(&request).is_ok();
    request.payee_statement = Some(cell.payee(1, TO, "Abebe Bikila", Match::None));
    let another = cell.decide(&request).is_ok();
    assert_eq!((unchecked, another), (false, false));
}

// Verifies: GRD-022, GRD-027.
#[test]
fn an_approval_in_another_currency_counts_no_total_that_nobody_has_proven() {
    let mut cell = Cell::new();
    let phone = Phone::new(1);
    cell.enrol(&phone);
    let label = Label::read("4711").unwrap();
    cell.registers.labels.insert(
        "card:CRD1".into(),
        Labelled {
            persons: BTreeSet::from([party(1).write()]),
            label: label.clone(),
        },
    );
    let dollars = Currency::read("USD").unwrap();
    let amount = Amount::new(90_000).unwrap();
    let approval = id::<proofs::ApprovalId>("apr", 1);
    let binding = Binding {
        reference: Reference::Approval(approval.clone()),
        until: after(noon(), HOUR),
    };
    // 900.00 of the one currency for 1.00 of the other.
    let facts = CardOnline {
        card: Account::card(&label).unwrap(),
        amount: Money::of(amount, &dollars).unwrap(),
        shop: name("Shop"),
        country: Country::read("et").unwrap(),
        total: Some(money(100)),
    };
    let instruction = cell.instruction(|body| {
        body.act = text("online_approval");
        body.movement = Ordered::OnlineApproval(approval);
        body.exit = Exit::Card;
        body.to = text("card:CRD1");
        body.amount = amount;
        body.currency = dollars.clone();
    });
    let asked = Seen::Card(CardSeen {
        asks: CardAsk::Approval,
        card: text("CRD1"),
        amount,
        currency: dollars,
        merchant_hash: Hash::of(b"Shop"),
        merchant_code: text("5411"),
        entry: text("chip"),
    });
    let evidence = vec![
        Evidence::Person(vec![phone.confirm(&facts, &binding)]),
        Evidence::Card(said(&cell, 1, "ref-1", asked)),
    ];
    let decided = cell.decide(&asks(instruction, evidence));
    assert!(decided.is_err(), "the caps have counted 1.00");
}
