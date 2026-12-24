// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What may happen once and how much: second attempts, proven money, clocks and caps.

use proofs::{Amount, Currency, Hash, SeenResult, Word as _};

use super::bench::{TO, hash_of, money, noon, party, text};
use super::cell::Cell;
use crate::decision::caps::{Bucket, Window};
use crate::decision::settle::Attempt;
use crate::refusal::GuardError;
use crate::request::{EndedAttempt, Evidence, PermitRequest};
use crate::time::{DAY, HOUR, MINUTE, SECOND, after, before, start_of};

use super::decision::{payment, quote, ready};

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

/// Counted for person 1, `hours` before the running hour.
fn paid(hours: u64, amount: u64) -> Bucket {
    Bucket {
        scope: format!("party:{}", party(1).write()),
        window: Window::Hour,
        start: before(start_of(noon(), HOUR, 0), hours * HOUR),
        currency: crate::tests::bench::etb(),
        amount,
        count: 1,
    }
}

// Verifies: GRD-022.
#[test]
fn a_cap_is_reached_above_its_value_and_not_at_it() {
    let (mut cell, _, request) = ready();
    // The cap of a day is 120,000.00 and the request asks for 500.00.
    cell.books.buckets = vec![paid(0, 12_000_000 - 50_000)];
    assert!(cell.decide(&request).is_ok());
    cell.books.buckets = vec![paid(0, 12_000_000 - 49_999)];
    assert!(matches!(
        cell.refusal(&request),
        GuardError::CapReached { .. }
    ));
}

// Verifies: GRD-022.
#[test]
fn the_day_of_a_person_runs_across_the_hours() {
    let (mut cell, _, request) = ready();
    let much = 12_000_000 - 49_999;
    cell.books.buckets = vec![paid(24, much)];
    let again = Some(after(start_of(noon(), HOUR, 0), HOUR));
    assert_eq!(cell.refusal(&request), GuardError::CapReached { again });
    cell.books.buckets = vec![paid(25, much)];
    assert!(cell.decide(&request).is_ok());
    // Two halves of one day in different hours count together.
    cell.books.buckets = vec![paid(23, much / 2), paid(1, much - much / 2)];
    assert!(matches!(
        cell.refusal(&request),
        GuardError::CapReached { .. }
    ));
}

// Verifies: GRD-022, GRD-025.
#[test]
fn a_second_request_sees_what_the_first_has_taken() {
    let (mut cell, phone, first) = ready();
    let decided = cell.decide(&first).unwrap();
    let under = &decided.grant.counted_under;
    let own = (format!("party:{}", party(1).write()), Window::Hour);
    assert!(under.contains(&own), "{under:?}");
    assert!(under.contains(&("sign".to_owned(), Window::Minute)));
    let mut second = first.clone();
    second.instruction = cell.instruction_no(2, |_| ());
    second.evidence = vec![Evidence::Person(vec![phone.confirm(&payment(), &quote(2))])];
    assert!(cell.decide(&second).is_ok());
    cell.remember(&decided);
    // The first permit is not yet in the proven amount.
    let cover = cell.books.cover.as_mut().unwrap();
    cover.available = 100_999;
    cover.outstanding = 50_500;
    cell.registers.policy.content.cover_allowance.clear();
    assert_eq!(cell.refusal(&second), GuardError::NotCovered);
    cell.books.cover.as_mut().unwrap().available = 101_000;
    assert!(cell.decide(&second).is_ok());
    // What the first has taken, and what was there before.
    cell.books.buckets = vec![paid(0, 50_000), paid(1, 12_000_000 - 99_999)];
    assert!(matches!(
        cell.refusal(&second),
        GuardError::CapReached { .. }
    ));
}

// Verifies: GRD-022, GRD-025.
#[test]
fn sums_that_would_overflow_are_refused() {
    let (mut cell, _, request) = ready();
    cell.books.buckets = vec![paid(0, u64::MAX), paid(1, u64::MAX)];
    assert!(matches!(
        cell.refusal(&request),
        GuardError::CapReached { .. }
    ));
    cell.books.buckets.clear();
    let cover = cell.books.cover.as_mut().unwrap();
    cover.available = u64::MAX;
    cover.outstanding = u64::MAX;
    assert_eq!(cell.refusal(&request), GuardError::NotCovered);
}

// Verifies: GRD-001, GRD-022.
#[test]
fn a_clock_set_back_neither_decides_nor_forgets() {
    let (mut cell, _, request) = ready();
    cell.books.last = Some(after(noon(), 1));
    assert_eq!(cell.refusal(&request), GuardError::GuardUnavailable);
    cell.books.last = Some(noon());
    // What was counted at a later hour than this clock shows still counts.
    let mut later = paid(0, 12_000_000);
    later.start = after(later.start, 3 * HOUR);
    cell.books.buckets = vec![later];
    assert!(matches!(
        cell.refusal(&request),
        GuardError::CapReached { .. }
    ));
}

// Verifies: GRD-021.
#[test]
fn a_policy_that_does_not_act_yet_decides_nothing() {
    let (mut cell, _, request) = ready();
    for effective_at in [None, Some(after(noon(), 1))] {
        cell.registers.policy.effective_at = effective_at;
        assert_eq!(cell.refusal(&request), GuardError::GuardUnavailable);
    }
}
