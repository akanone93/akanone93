// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The pure decision for a payment that a person confirms, and every way to change it.

use proofs::{
    Amount, Binding, Currency, Exit, Hash, Match, MovementType, Owner, Payee, PayeeName, Payment,
    ProofClass, QuoteId, Reference, Restriction, Scope, SeenResult, ServiceLevel, Step, Word as _,
};

use super::bench::{Cell, Phone, TO, asks, hash_of, id, money, name, noon, party, text};
use crate::decision::caps::{Bucket, Window};
use crate::decision::settle::{Attempt, UsedBefore};
use crate::decision::stops::Held;
use crate::refusal::GuardError;
use crate::request::{EndedAttempt, Evidence, PermitRequest};
use crate::time::{DAY, HOUR, MINUTE, SECOND, after, before, start_of};

pub(crate) fn payment() -> Payment {
    Payment {
        movement: MovementType::InstantOut,
        step: Step::Order,
        amount: money(50_000),
        payee: Payee::new(proofs::Destination::read(TO).unwrap(), None).unwrap(),
        name: PayeeName::Confirmed(name("Abebe Bikila")),
        charges: money(500),
        exchange: None,
        date: None,
        from: None,
    }
}

pub(crate) fn quote(n: u64) -> Binding {
    Binding {
        reference: Reference::Quote(id::<QuoteId>("qte", n)),
        until: after(noon(), HOUR),
    }
}

/// A cell in which person 1 has confirmed 500.00, and the request for it.
pub(crate) fn ready() -> (Cell, Phone, PermitRequest) {
    let mut cell = Cell::new();
    let phone = Phone::new(1);
    cell.enrol(&phone);
    let confirmed = phone.confirm(&payment(), &quote(1));
    let mut request = asks(
        cell.instruction(|_| ()),
        vec![Evidence::Person(vec![confirmed])],
    );
    request.payee_statement = Some(cell.payee(1, TO, "Abebe Bikila", Match::Exact));
    (cell, phone, request)
}

// Verifies: GRD-001, GRD-002, GRD-003, GRD-020.
#[test]
fn a_confirmed_payment_with_proven_money_gets_a_permit() {
    let (cell, _, request) = ready();
    let decided = cell.decide(&request).unwrap();
    assert_eq!(decided.grant.charges, 500);
    assert_eq!(decided.grant.allowance, 0);
    assert_eq!(decided.grant.cover_batch, 7);
    assert_eq!(decided.backed.uses.len(), 1);
    // The payee statement only: the confirmation with a key needs no word of the PIN service.
    assert_eq!(decided.statements.len(), 1);
}

// Verifies: GRD-001.
#[test]
fn an_instruction_that_is_not_the_engines_is_refused() {
    let (cell, _, request) = ready();
    let refused = |text: String| {
        let request = PermitRequest {
            instruction: text,
            ..request.clone()
        };
        assert_eq!(cell.refusal(&request), GuardError::InstructionInvalid);
    };
    refused("no statement".into());
    refused(String::new());
    // One changed letter in payload or signature.
    let mut broken = request.instruction.clone();
    broken.replace_range(200..201, if &broken[200..201] == "A" { "B" } else { "A" });
    refused(broken);
    // The same content signed by the watch, by the connector, and a statement of another kind.
    let body = super::bench::instruct(cell.now, 1);
    let named = "itr_01jv0000000000000000000001";
    for peer in [&cell.watch, &cell.connector] {
        let common = peer.common(named, cell.now, body.not_after);
        refused(peer.sign(&common, &body));
        let mut common = common;
        common.iss = text(&cell.engine.identity);
        refused(peer.sign(&common, &body));
    }
    refused(request.payee_statement.clone().unwrap());
    // For another cell, another environment and another receiver.
    let common = cell.engine.common(named, cell.now, body.not_after);
    let mut other = common.clone();
    other.cell = id("cel", 9);
    refused(cell.engine.sign(&other, &body));
    let mut other = common.clone();
    other.env = proofs::Env::Live;
    refused(cell.engine.sign(&other, &body));
    let mut other = common;
    other.aud = vec![text(&cell.watch.identity)];
    refused(cell.engine.sign(&other, &body));
    // Forms that nobody knows.
    refused(cell.instruction(|body| body.act = text("gift")));
    refused(cell.instruction(|body| body.to = text("somewhere")));
    refused(cell.instruction(|body| body.connector = Some(text("unknown"))));
    refused(cell.instruction(|body| body.payer = Owner::Institution(id("ins", 2))));
}

// Verifies: GRD-001.
#[test]
fn an_instruction_out_of_its_time_is_refused() {
    let (mut cell, _, request) = ready();
    cell.now = after(noon(), 10 * MINUTE);
    assert_eq!(cell.refusal(&request), GuardError::InstructionInvalid);
    cell.now = before(noon(), 2 * SECOND);
    assert_eq!(cell.refusal(&request), GuardError::InstructionInvalid);
}

// Verifies: GRD-002.
// Example: GRD-002/a
#[test]
fn an_invented_signature_is_worth_nothing() {
    let (cell, phone, request) = ready();
    let mut forged = phone.confirm(&payment(), &quote(1));
    forged.signature = Some([1; 64]);
    let refused = |confirmation| {
        let mut request = request.clone();
        request.evidence = vec![Evidence::Person(vec![confirmation])];
        cell.refusal(&request)
    };
    assert_eq!(refused(forged), GuardError::EvidenceInvalid);
    // Signed with the phone key in place of the approval key.
    let mut other = phone.confirm(&payment(), &quote(1));
    other.key = Some(phone.phone.thumbprint());
    assert_eq!(refused(other), GuardError::EvidenceInvalid);
    // A key that nobody has entered.
    let stranger = Phone::new(2);
    let unknown = stranger.confirm(&payment(), &quote(1));
    assert_eq!(refused(unknown), GuardError::KeyUnknown);
    // A challenge that does not belong to the content.
    let mut other = phone.confirm(&payment(), &quote(1));
    other.challenge = Hash::of(b"another");
    assert_eq!(refused(other), GuardError::EvidenceInvalid);
    // A PIN that nobody has proven.
    let mut pin = phone.confirm(&payment(), &quote(1));
    pin.method = crate::request::ConfirmationMethod::Pin;
    pin.key = Some(phone.phone.thumbprint());
    assert_eq!(refused(pin), GuardError::EvidenceInvalid);
}

// Verifies: GRD-020.
// Example: GRD-020/b
#[test]
fn a_confirmation_opens_only_the_own_account() {
    let (mut cell, _, request) = ready();
    // The account of the instruction belongs to somebody else.
    cell.books = super::bench::books(party(2));
    assert_eq!(cell.refusal(&request), GuardError::NotOwner);
    // The engine names the owner of the account as the payer: then the key is of somebody else.
    let mut other = request.clone();
    other.instruction = cell.instruction(|body| body.payer = Owner::Party(party(2)));
    assert_eq!(cell.refusal(&other), GuardError::EvidenceInvalid);
    // The watch does not know the account.
    cell.books.cover = None;
    assert_eq!(cell.refusal(&request), GuardError::NotCovered);
}

// Verifies: GRD-003.
// Example: GRD-003/a
#[test]
fn every_changed_fact_is_another_content() {
    let (cell, _, request) = ready();
    let refused = |change: fn(&mut proofs::Instruction)| {
        let mut request = request.clone();
        request.instruction = cell.instruction(change);
        request.payee_statement =
            Some(cell.payee(2, "phone:+251911223345", "Abebe Bikila", Match::Exact));
        cell.refusal(&request)
    };
    let to = |body: &mut proofs::Instruction| body.to = text("phone:+251911223345");
    assert_eq!(refused(to), GuardError::ContentDiffers);
    let refused = |change: fn(&mut proofs::Instruction)| {
        let mut request = request.clone();
        request.instruction = cell.instruction(change);
        cell.refusal(&request)
    };
    let amount = |body: &mut proofs::Instruction| body.amount = Amount::new(50_001).unwrap();
    assert_eq!(refused(amount), GuardError::ContentDiffers);
    let currency = |body: &mut proofs::Instruction| body.currency = Currency::read("USD").unwrap();
    assert_eq!(refused(currency), GuardError::ContentDiffers);
    // Another kind of movement with another act.
    let act = |body: &mut proofs::Instruction| {
        body.act = text("bill_payment");
        body.exit = Exit::Biller;
    };
    assert_eq!(refused(act), GuardError::ContentDiffers);
}

// Verifies: GRD-003.
#[test]
fn a_payment_for_a_later_day_does_not_leave_today() {
    let (mut cell, phone, mut request) = ready();
    let mut later = payment();
    later.date = Some(proofs::Date::new(2026, 12, 24).unwrap());
    let mut binding = quote(1);
    binding.until = after(noon(), 2 * DAY);
    let confirmed = phone.confirm(&later, &binding);
    request.evidence = vec![Evidence::Person(vec![confirmed])];
    assert_eq!(cell.refusal(&request), GuardError::ContentDiffers);
    cell.now = after(noon(), 12 * HOUR);
    cell.books.heard = None;
    request.instruction = cell.instruction(|_| ());
    // Without a word of the watch only the service level safe is left.
    assert_eq!(cell.refusal(&request), GuardError::Stopped);
    let at = cell.now;
    cell.books.heard = Some(crate::decision::settle::Heard { at, received: at });
    assert!(cell.decide(&request).is_ok());
}

// Verifies: GRD-007.
// Example: GRD-007/a
#[test]
fn the_name_must_be_the_one_that_the_connector_gave() {
    let (cell, phone, request) = ready();
    let with = |statement: Option<String>, shown: PayeeName| {
        let mut request = request.clone();
        let mut facts = payment();
        facts.name = shown;
        request.evidence = vec![Evidence::Person(vec![phone.confirm(&facts, &quote(1))])];
        request.payee_statement = statement;
        cell.decide(&request).map(|_| ()).err()
    };
    let shown = || PayeeName::Confirmed(name("Abebe Bikila"));
    let other = cell.payee(3, TO, "Sara Bekele", Match::Exact);
    assert_eq!(with(Some(other), shown()), Some(GuardError::ContentDiffers));
    // Nobody was asked, or the answer was another one: then the mark must say so.
    assert_eq!(with(None, shown()), Some(GuardError::ContentDiffers));
    for matched in [Match::Close, Match::None, Match::NotChecked] {
        let statement = cell.payee(4, TO, "Abebe Bikila", matched);
        assert_eq!(
            with(Some(statement), shown()),
            Some(GuardError::ContentDiffers)
        );
    }
    let differs = PayeeName::Differs(name("Abebe Bikila"));
    let statement = cell.payee(5, TO, "Abebe Bikila", Match::None);
    assert_eq!(with(Some(statement), differs), None);
    let unchecked = PayeeName::NotChecked(Some(name("Abebe Bikila")));
    assert_eq!(with(None, unchecked), None);
    // A statement for another destination proves nothing.
    let statement = cell.payee(6, "phone:+251911223345", "Abebe Bikila", Match::Exact);
    assert_eq!(
        with(Some(statement), shown()),
        Some(GuardError::EvidenceInvalid)
    );
}

// Verifies: GRD-019.
// Example: GRD-019/a
#[test]
fn a_release_that_is_not_on_the_list_is_refused() {
    let (mut cell, _, request) = ready();
    cell.registers.releases = proofs::Releases::new(Vec::new()).unwrap();
    assert_eq!(cell.refusal(&request), GuardError::EvidenceInvalid);
}

// Verifies: GRD-010, GRD-014.
#[test]
fn a_key_that_has_ended_or_waits_signs_nothing() {
    let (mut cell, phone, request) = ready();
    let print = phone.approval.thumbprint().write();
    cell.registers.keys.get_mut(&print).unwrap().waiting = true;
    assert_eq!(cell.refusal(&request).code(), "WLT-2660");
    cell.registers.keys.get_mut(&print).unwrap().ended = true;
    assert_eq!(cell.refusal(&request), GuardError::EvidenceInvalid);
}

// Verifies: GRD-008.
#[test]
fn a_class_or_exit_that_the_table_does_not_name_is_refused() {
    let (cell, _, request) = ready();
    let refused = |change: fn(&mut proofs::Instruction)| {
        let mut request = request.clone();
        request.instruction = cell.instruction(change);
        assert_eq!(cell.refusal(&request), GuardError::ClassNotAllowed);
    };
    refused(|body| body.class = ProofClass::Company);
    refused(|body| body.exit = Exit::Bank);
    refused(|body| body.exit = Exit::Wallet);
    refused(|body| body.act = text("p2p_transfer"));
    // Evidence of one class twice, and of a class that nobody asked for.
    let mut twice = request.clone();
    twice.evidence.extend(request.evidence.clone());
    assert_eq!(cell.refusal(&twice), GuardError::ClassNotAllowed);
    let mut more = request.clone();
    more.evidence.push(Evidence::Card(String::new()));
    assert_eq!(cell.refusal(&more), GuardError::ClassNotAllowed);
    let mut none = request;
    none.evidence.clear();
    assert_eq!(cell.refusal(&none), GuardError::ClassNotAllowed);
}

// Verifies: GRD-015, GRD-001.
#[test]
fn an_order_of_the_watch_holds_back_what_it_names() {
    let (cell, phone, request) = ready();
    let print = phone.approval.thumbprint().write();
    let scopes = [
        Scope::Cell,
        Scope::Exit(Exit::Network),
        Scope::Connector(text(super::bench::CONNECTOR)),
        Scope::Party(party(1)),
        Scope::Account(id("lac", 1)),
        Scope::Key(text(&print)),
        Scope::Part(text("engine")),
        Scope::Part(text("guard")),
    ];
    for scope in scopes {
        let (mut cell, _, request) = ready();
        let mut held = Held {
            scope,
            restriction: Restriction::Stop,
            until: Some(after(noon(), MINUTE)),
        };
        cell.registers.stops.held = vec![held.clone()];
        assert_eq!(cell.refusal(&request), GuardError::Stopped);
        held.until = Some(noon());
        cell.registers.stops.held = vec![held];
        assert!(cell.decide(&request).is_ok());
    }
    let mut cell = cell;
    cell.registers.stops.held = vec![Held {
        scope: Scope::Party(party(2)),
        restriction: Restriction::Stop,
        until: None,
    }];
    assert!(cell.decide(&request).is_ok());
    // A missing number may be an order for anything.
    cell.registers.stops.gap = true;
    assert_eq!(cell.refusal(&request), GuardError::Stopped);
    cell.registers.stops.gap = false;
    for level in [ServiceLevel::ReadOnly, ServiceLevel::Closed] {
        cell.registers.stops.level = level;
        assert_eq!(cell.refusal(&request), GuardError::Stopped);
    }
}

// Verifies: GRD-005, GRD-004.
#[test]
fn a_confirmation_is_used_once() {
    let (mut cell, _, request) = ready();
    let decided = cell.decide(&request).unwrap();
    let used = &decided.backed.uses[0];
    let other: proofs::MovementId = id("mov", 9);
    cell.books.uses.insert(
        used.reference.clone(),
        UsedBefore {
            hash: used.hash,
            amount: 50_000,
            count: 1,
            items: [("-".into(), other.write())].into(),
        },
    );
    assert_eq!(cell.refusal(&request), GuardError::AlreadyUsed);
    // The same request key or ID with another instruction.
    cell.books.uses.clear();
    cell.books.taken = true;
    assert_eq!(cell.refusal(&request), GuardError::InstructionInvalid);
}

// Verifies: GRD-002, GRD-005.
#[test]
fn a_statement_id_with_two_contents_is_refused() {
    let (mut cell, _, request) = ready();
    let decided = cell.decide(&request).unwrap();
    let used = &decided.statements[0];
    let name = (used.issuer.clone(), used.id.clone());
    cell.books
        .statements
        .insert(name.clone(), (used.hash, "another".into()));
    // An answer to a name check is good for more than one payment to this destination.
    assert!(cell.decide(&request).is_ok());
    cell.books
        .statements
        .insert(name, ([0; 32], "another".into()));
    assert_eq!(cell.refusal(&request), GuardError::EvidenceInvalid);
}

fn first_attempt(cell: &Cell, request: &PermitRequest) -> Attempt {
    let decided = cell.decide(request).unwrap();
    Attempt {
        instruction: hash_of(&request.instruction),
        permit: Some(Hash::of(b"the first permit")),
        posting: false,
        expires: after(noon(), 10 * MINUTE),
        amount: 50_000,
        currency: "ETB".into(),
        charges: 500,
        evidence: decided.backed.evidence,
        dead: false,
    }
}

// Verifies: GRD-006.
// Example: GRD-006/a
#[test]
fn a_second_permit_needs_the_proof_that_the_first_is_dead() {
    let (mut cell, phone, mut request) = ready();
    let first = first_attempt(&cell, &request);
    let pair = (first.instruction, first.permit.unwrap());
    cell.books.attempts = vec![first.clone()];
    let next = |cell: &Cell, ended: Option<(String, String)>| {
        let mut next = request.clone();
        next.instruction = cell.instruction_no(1, |body| body.request_key = text("request-2"));
        next.ended_attempt = ended.map(|(outcome_statement, gate_statement)| EndedAttempt {
            outcome_statement,
            gate_statement,
        });
        cell.decide(&next).map(|_| ()).err()
    };
    let proof = |cell: &Cell, result, status| {
        Some((
            cell.outcome(8, pair, result),
            cell.answered(8, pair, status),
        ))
    };
    let dead = SeenResult::NotExecuted;
    assert_eq!(next(&cell, None), Some(GuardError::AlreadyUsed));
    // The first permit is still in time.
    let ended = proof(&cell, dead, None);
    assert_eq!(next(&cell, ended), Some(GuardError::AlreadyUsed));
    cell.now = after(noon(), 11 * MINUTE);
    let at = cell.now;
    cell.books.heard = Some(crate::decision::settle::Heard { at, received: at });
    assert_eq!(next(&cell, None), Some(GuardError::AlreadyUsed));
    for ended in [
        proof(&cell, SeenResult::Unknown, None),
        proof(&cell, SeenResult::Executed, None),
        // The gate has seen an answer that is no refusal.
        proof(&cell, dead, Some("ACSC")),
    ] {
        assert_eq!(next(&cell, ended), Some(GuardError::EvidenceInvalid));
    }
    // The proof for another attempt, and two statements about different ones.
    let other = (pair.0, Hash::of(b"another permit"));
    let ended = Some((cell.outcome(9, other, dead), cell.answered(9, other, None)));
    assert_eq!(next(&cell, ended), Some(GuardError::AlreadyUsed));
    let ended = Some((cell.outcome(9, pair, dead), cell.answered(9, other, None)));
    assert_eq!(next(&cell, ended), Some(GuardError::EvidenceInvalid));
    assert_eq!(next(&cell, proof(&cell, dead, None)), None);
    assert_eq!(next(&cell, proof(&cell, dead, Some("RJCT"))), None);
    // A permit that was never signed may have got lost on its way: nothing can prove it dead.
    cell.books.attempts[0].permit = None;
    let ended = proof(&cell, dead, None);
    assert_eq!(next(&cell, ended), Some(GuardError::AlreadyUsed));
    // Another amount for the same movement.
    cell.books.attempts = vec![first];
    let mut more = payment();
    more.amount = money(60_000);
    request.evidence = vec![Evidence::Person(vec![phone.confirm(&more, &quote(2))])];
    request.instruction = cell.instruction(|body| body.amount = Amount::new(60_000).unwrap());
    let ended = proof(&cell, dead, None).unwrap();
    request.ended_attempt = Some(EndedAttempt {
        outcome_statement: ended.0,
        gate_statement: ended.1,
    });
    assert_eq!(cell.refusal(&request), GuardError::AlreadyUsed);
}

// Verifies: GRD-020, GRD-021.
// Example: GRD-020/a
#[test]
fn only_proven_money_leaves() {
    let (mut cell, _, request) = ready();
    let mut with = |available: u64, outstanding: u64, used: bool| {
        let cover = cell.books.cover.as_mut().unwrap();
        cover.available = available;
        cover.outstanding = outstanding;
        cell.books.allowance_used = used;
        cell.decide(&request).map(|decided| decided.grant.allowance)
    };
    assert_eq!(with(50_500, 0, true).unwrap(), 0);
    // Charges count, permits that the watch has not seen count, and the allowance counts once.
    assert_eq!(with(50_499, 0, true).err(), Some(GuardError::NotCovered));
    assert_eq!(with(50_499, 0, false).unwrap(), 1);
    assert_eq!(
        with(100_000, 49_501, true).err(),
        Some(GuardError::NotCovered)
    );
    assert_eq!(with(0, 449_500, false).unwrap(), 500_000);
    assert_eq!(with(0, 449_501, false).err(), Some(GuardError::NotCovered));
}

// Verifies: GRD-001.
#[test]
fn a_clock_that_was_turned_back_gives_no_permit() {
    let (mut cell, _, request) = ready();
    cell.books.last = Some(after(noon(), 1));
    assert_eq!(cell.refusal(&request), GuardError::GuardUnavailable);
    cell.books.last = None;
    let ahead = after(noon(), 2 * SECOND + 1);
    cell.books.heard.as_mut().unwrap().at = ahead;
    assert_eq!(cell.refusal(&request), GuardError::GuardUnavailable);
    // The instance that heard the watch was more than 2 s ahead of it.
    let heard = cell.books.heard.as_mut().unwrap();
    heard.at = before(noon(), 5 * SECOND);
    heard.received = before(noon(), 2 * SECOND);
    assert_eq!(cell.refusal(&request), GuardError::GuardUnavailable);
}

// Verifies: GRD-023.
#[test]
fn silence_of_the_watch_reduces_and_then_stops() {
    let (mut cell, _, request) = ready();
    let since = |cell: &mut Cell, millis: u64| {
        let at = before(noon(), millis);
        cell.books.heard = Some(crate::decision::settle::Heard { at, received: at });
    };
    // 29,999.50 were counted: that fits the full cap of the person and not the reduced one.
    cell.books.buckets = vec![bucket("party", Window::Hour, 0, 2_999_950)];
    since(&mut cell, 10 * MINUTE);
    assert!(cell.decide(&request).is_ok());
    since(&mut cell, 10 * MINUTE + 1);
    assert_eq!(cell.refusal(&request).code(), "WLT-2658");
    cell.books.buckets.clear();
    assert!(cell.decide(&request).is_ok());
    since(&mut cell, HOUR + 1);
    assert_eq!(cell.refusal(&request), GuardError::Stopped);
    // What was used before still works, up to the quiet cap.
    cell.books.paid_before = true;
    assert!(cell.decide(&request).is_ok());
    cell.books.buckets = vec![bucket("party", Window::Hour, 0, 950_001)];
    assert_eq!(cell.refusal(&request).code(), "WLT-2658");
}

fn bucket(name: &str, window: Window, ago: u64, amount: u64) -> Bucket {
    let length = match window {
        Window::Minute => MINUTE,
        Window::Day => DAY,
        _ => HOUR,
    };
    let scope = match name {
        "exit" => "exit:network".to_owned(),
        "sign" => "sign".to_owned(),
        "destination" => format!("destination:network/{}", Hash::of(TO.as_bytes()).write()),
        name => format!("{name}:{}", party(1).write()),
    };
    Bucket {
        scope,
        window,
        start: start_of(before(noon(), ago), length, 0),
        currency: super::bench::etb(),
        amount,
        count: 1,
    }
}

// Verifies: GRD-022, GRD-024, GRD-025.
// Example: GRD-024/a
#[test]
fn each_cap_refuses_above_its_value_and_says_until_when() {
    let (mut cell, _, request) = ready();
    let next_minute = Some(after(noon(), MINUTE));
    let cases = [
        ("exit", Window::Minute, 50_000_000, next_minute),
        ("exit", Window::Hour, 300_000_000, Some(after(noon(), HOUR))),
        (
            "exit",
            Window::Day,
            1_000_000_000,
            Some(after(noon(), 12 * HOUR)),
        ),
        (
            "party",
            Window::Hour,
            12_000_000,
            Some(after(noon(), 25 * HOUR)),
        ),
        (
            "destination",
            Window::Hour,
            60_000_000,
            Some(after(noon(), 25 * HOUR)),
        ),
    ];
    for (name, window, cap, again) in cases {
        cell.books.buckets = vec![bucket(name, window, 0, cap - 50_000)];
        assert!(cell.decide(&request).is_ok(), "{name}");
        cell.books.buckets = vec![bucket(name, window, 0, cap - 49_999)];
        assert_eq!(
            cell.refusal(&request),
            GuardError::CapReached { again },
            "{name}"
        );
    }
    // The window has passed.
    cell.books.buckets = vec![
        bucket("exit", Window::Minute, MINUTE, 50_000_000),
        bucket("party", Window::Hour, 25 * HOUR, 12_000_000),
    ];
    assert!(cell.decide(&request).is_ok());
    // The rolling window opens when enough of it is gone.
    cell.books.buckets = vec![
        bucket("party", Window::Hour, 20 * HOUR, 6_000_000),
        bucket("party", Window::Hour, HOUR, 6_000_000),
    ];
    let again = Some(after(noon(), 5 * HOUR));
    assert_eq!(cell.refusal(&request), GuardError::CapReached { again });
}

// Verifies: GRD-022, GRD-043.
#[test]
fn numbers_of_permits_have_caps_as_well() {
    let (mut cell, _, request) = ready();
    let mut many = bucket("exit", Window::Minute, 0, 1);
    many.count = 100;
    cell.books.buckets = vec![many.clone()];
    let again = Some(after(noon(), MINUTE));
    assert_eq!(cell.refusal(&request), GuardError::CapReached { again });
    many.count = 1800;
    many.scope = "sign".into();
    cell.books.buckets = vec![many];
    assert_eq!(cell.refusal(&request), GuardError::CapReached { again });
}

// Verifies: GRD-022.
#[test]
fn an_amount_above_a_cap_is_never_possible() {
    let (mut cell, phone, mut request) = ready();
    let mut much = payment();
    much.amount = money(12_000_001);
    request.evidence = vec![Evidence::Person(vec![phone.confirm(&much, &quote(1))])];
    request.instruction = cell.instruction(|body| body.amount = Amount::new(12_000_001).unwrap());
    let never = GuardError::CapReached { again: None };
    assert_eq!(cell.refusal(&request), never);
    // A currency for which the policy has no cap.
    let dollars = Currency::read("USD").unwrap();
    let mut other = payment();
    other.amount = proofs::Money::new(50_000, dollars.clone()).unwrap();
    other.charges = proofs::Money::new(0, dollars.clone()).unwrap();
    request.evidence = vec![Evidence::Person(vec![phone.confirm(&other, &quote(1))])];
    request.instruction = cell.instruction(|body| body.currency = dollars.clone());
    cell.books.buckets.clear();
    // The account that the watch speaks of is one of another currency.
    assert_eq!(cell.refusal(&request), GuardError::NotCovered);
    cell.books.cover.as_mut().unwrap().currency = None;
    assert_eq!(cell.refusal(&request), GuardError::NotCovered);
    cell.books.cover.as_mut().unwrap().currency = Some(dollars);
    assert_eq!(cell.refusal(&request), never);
}

// Verifies: GRD-011.
// Example: GRD-011/a
#[test]
fn a_quiet_period_leaves_only_the_quiet_cap() {
    let (mut cell, phone, mut request) = ready();
    // The PIN was recovered at 10:00, two hours ago.
    let ends = after(before(noon(), 2 * HOUR), 72 * HOUR);
    cell.registers.quiet.insert(party(1).write(), ends);
    let decided = cell.decide(&request).unwrap();
    assert!(decided.grant.quiet);
    let mut much = payment();
    much.amount = money(1_000_001);
    let small = request.clone();
    request.evidence = vec![Evidence::Person(vec![phone.confirm(&much, &quote(2))])];
    request.instruction = cell.instruction(|body| body.amount = Amount::new(1_000_001).unwrap());
    let again = Some(ends);
    assert_eq!(cell.refusal(&request), GuardError::CapReached { again });
    // Small ones only up to the cap together.
    cell.books.buckets = vec![bucket("quiet", Window::Hour, 0, 950_001)];
    let again = Some(after(noon(), 25 * HOUR));
    assert_eq!(cell.refusal(&small), GuardError::CapReached { again });
    cell.registers.quiet.insert(party(1).write(), noon());
    assert!(cell.decide(&request).is_ok());
}
