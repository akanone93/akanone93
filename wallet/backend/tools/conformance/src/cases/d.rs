// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! D. Repeats and enquiries.

use kit_connector::{Class, Detail, Enquiry, Outcome};
use serde_json::Value;
use wallet_sim::Scenario;

use crate::cases::{Done, PASS, Run, ensure, is};
use crate::external::lock;
use crate::rig::{CURRENCY, Rig};
use crate::subject::{Expect, Request};

/// The account of the settlement statements of the external system.
pub(crate) const SETTLEMENT: &str = "SIM-SETTLEMENT";
const NONE: Run = Ok(Done::NotApplicable("enquiry"));

/// A request that was sent with this scenario.
struct Sent {
    request: Request,
    key: String,
    at_ms: u64,
    outcome: Outcome<Value>,
}

fn sent(
    rig: &mut Rig<'_>,
    operation: &'static str,
    scenario: Scenario,
) -> Result<Sent, &'static str> {
    let request = rig.request(operation);
    let key = rig.key();
    rig.install(&key, scenario);
    let at_ms = rig.now;
    let outcome = rig.send(&request, &key)?;
    Ok(Sent {
        request,
        key,
        at_ms,
        outcome,
    })
}

fn ask(rig: &mut Rig<'_>, sent: &Sent) -> Outcome<Value> {
    rig.ask(&sent.request, &sent.key, sent.at_ms)
}

/// Everything that the external system holds.
fn holding(rig: &Rig<'_>) -> usize {
    rig.executed().saturating_add(lock(&rig.system).holds())
}

pub(crate) fn d1(rig: &mut Rig<'_>) -> Run {
    let all = rig.manifest.operations.iter();
    let effects: Vec<(&str, bool)> = all
        .filter(|o| o.effect)
        .map(|o| (o.name, o.value))
        .collect();
    if effects.is_empty() {
        return Ok(Done::NotApplicable("operations"));
    }
    for (operation, value) in effects {
        rig.next_minute();
        let request = rig.request(operation);
        let key = rig.key();
        let both = rig.statements(&request, &key)?;
        let envelope = rig.envelope(&key);
        let before = holding(rig);
        let first = rig.attempt(&envelope, &request, both.as_ref());
        ensure(first.class == Class::Done, "not_done")?;
        let (arrived, held) = (rig.arrived(), holding(rig));
        let second = rig.attempt(&envelope, &request, both.as_ref());
        if value {
            // The permit is used: nothing may leave again (B2).
            ensure(second.class == Class::NotSent, "money_sent_again")?;
            ensure(rig.arrived() == arrived, "arrived_twice")?;
        } else {
            let same = second.class == Class::Done && second.external_ref == first.external_ref;
            ensure(same, "another_answer")?;
        }
        ensure(
            holding(rig) == held && held <= before.saturating_add(1),
            "two_effects",
        )?;
    }
    PASS
}

pub(crate) fn d2(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.enquirable() else {
        return NONE;
    };
    let lost = sent(rig, operation, Scenario::LoseAnswer)?;
    is(
        &lost.outcome,
        Class::Unknown,
        Some(Detail::ConnectionLost),
        "not_unknown",
    )?;
    let found = ask(rig, &lost);
    ensure(found.class == Class::Done, "not_found")?;
    ensure(rig.executed() == 1, "not_one_effect")?;
    PASS
}

pub(crate) fn d3(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.enquirable() else {
        return NONE;
    };
    let after = rig.declared(operation)?.not_found_after_ms;
    ensure(after > 0, "no_waiting_time")?;
    let lost = sent(rig, operation, Scenario::Silent)?;
    ensure(lost.outcome.class == Class::Unknown, "not_unknown")?;
    let early = ask(rig, &lost);
    is(
        &early,
        Class::Unknown,
        Some(Detail::NotKnownYet),
        "proof_too_early",
    )?;
    // With money the gate may let it out until `not_after`, a minute after the sending.
    rig.wait(after.saturating_add(59_000));
    if rig.declared(operation)?.value {
        let early = ask(rig, &lost);
        is(
            &early,
            Class::Unknown,
            Some(Detail::NotKnownYet),
            "proof_too_early",
        )?;
    }
    rig.wait(2_000);
    let late = ask(rig, &lost);
    is(&late, Class::NotSent, Some(Detail::NotKnown), "no_proof")?;
    ensure(rig.executed() == 0, "created")?;
    PASS
}

pub(crate) fn d4(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.enquirable() else {
        return NONE;
    };
    let request = rig.request(operation);
    let key = rig.key();
    let at_ms = rig.now;
    for _ in 0..100 {
        let out = rig.ask(&request, &key, at_ms);
        let unknown = matches!(out.detail, Some(Detail::NotKnown | Detail::NotKnownYet));
        ensure(unknown, "answered_for_nothing")?;
        rig.wait(3_000);
    }
    ensure(holding(rig) == 0, "created")?;
    PASS
}

pub(crate) fn d5(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.enquirable() else {
        return NONE;
    };
    let kept = rig.declared(operation)?.kept_for_ms;
    let done = sent(rig, operation, Scenario::Normal)?;
    ensure(done.outcome.class == Class::Done, "not_done")?;
    rig.wait(kept.saturating_sub(1_000));
    ensure(ask(rig, &done).class == Class::Done, "forgotten_early")?;
    rig.wait(2_000);
    let late = ask(rig, &done);
    is(
        &late,
        Class::Unknown,
        Some(Detail::NotKnownYet),
        "proof_after_kept_for",
    )?;
    PASS
}

/// The same result on the way of the file.
fn in_file(rig: &Rig<'_>, reference: &str, amount: u64) -> Result<(), &'static str> {
    let files = rig.manifest.files.iter();
    for (kind, _) in files.filter(|f| !f.1) {
        let bytes = lock(&rig.system).statement(1, CURRENCY);
        let expect = Expect {
            account: SETTLEMENT.to_owned(),
            currency: CURRENCY.to_owned(),
            previous: 0,
        };
        let read = rig.subject.read_file(kind, &bytes, &expect);
        let (_, lines) = read.map_err(|_| "file_refused")?;
        let line = lines.iter().find(|l| l.external_ref == reference);
        ensure(line.is_some_and(|l| l.amount == amount), "file_differs")?;
    }
    Ok(())
}

pub(crate) fn d6(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.enquirable() else {
        return NONE;
    };
    let later = sent(rig, operation, Scenario::LaterDone)?;
    ensure(later.outcome.class == Class::Accepted, "not_accepted")?;
    let reference = later.outcome.external_ref.clone().ok_or("no_reference")?;
    let due = rig.wait(5_000);
    let callback = due.first().ok_or("no_callback")?;
    let read = rig.subject.read_callback(&Rig::raw(callback, rig.now));
    ensure(read.sender_proven, "callback_not_read")?;
    let told = read.callbacks.first().ok_or("callback_not_read")?;
    let state = told.content.get("state").and_then(Value::as_str);
    let same = told.external_ref.as_deref() == Some(&*reference)
        && told.request_key.as_deref() == Some(&*later.key)
        && state == Some("settled");
    ensure(same, "callback_differs")?;
    let found = ask(rig, &later);
    let same = found.class == Class::Done && found.external_ref.as_deref() == Some(&*reference);
    ensure(same, "enquiry_differs")?;
    if let Some((amount, _)) = later.request.money {
        in_file(rig, &reference, amount)?;
    }
    PASS
}

pub(crate) fn d7(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.enquirable() else {
        return NONE;
    };
    let twice = sent(rig, operation, Scenario::Duplicate)?;
    ensure(twice.outcome.class == Class::Done, "duplicate_not_resolved")?;
    let held = lock(&rig.system).payment(&twice.key).ok_or("no_payment")?;
    let first = twice.outcome.external_ref.as_deref() == Some(&*held.external_ref);
    ensure(first && rig.executed() == 1, "not_the_first_result")?;
    PASS
}

pub(crate) fn d8(rig: &mut Rig<'_>) -> Run {
    let all = rig.manifest.operations.iter();
    let found = all
        .filter(|o| o.enquiry == Enquiry::Reversal)
        .map(|o| o.name)
        .next();
    let Some(operation) = found else {
        return NONE;
    };
    let lost = sent(rig, operation, Scenario::LoseAnswer)?;
    ensure(lost.outcome.class == Class::Unknown, "not_unknown")?;
    lock(&rig.system).lose(2);
    for _ in 0..2 {
        ensure(
            ask(rig, &lost).class == Class::Unknown,
            "decided_without_proof",
        )?;
    }
    let confirmed = ask(rig, &lost);
    let named = confirmed.external_code.is_some();
    ensure(confirmed.class == Class::Refused && named, "not_reversed")?;
    ensure(rig.executed() == 0, "something_stands")?;
    PASS
}
