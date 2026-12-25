// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! E. Statements.

use kit_connector::{Class, Outcome};
use proofs::{Connector, Hash, Match, Seen, SeenResult};
use serde_json::Value;
use wallet_sim::Scenario;

use crate::cases::{Done, PASS, Run, ensure};
use crate::rig::{CONNECTOR, Rig};

const NO_MONEY: Run = Ok(Done::NotApplicable("value"));

/// The genuine statement of an answer, about the last message the gate passed on.
fn stated(rig: &Rig<'_>, outcome: &Outcome<Value>) -> Result<Connector, &'static str> {
    let text = outcome.statement.as_deref().ok_or("no_statement")?;
    let body = rig
        .keyring
        .stated(text, rig.now)
        .ok_or("statement_invalid")?;
    ensure(body.connector.as_str() == CONNECTOR, "other_connector")?;
    let raw = rig.answered().ok_or("no_message")?;
    ensure(body.raw_hash.as_bytes() == &raw, "another_message")?;
    let record = outcome.record.as_ref().and_then(|r| r.answer_hash);
    ensure(record == Some(raw), "another_message")?;
    Ok(body)
}

/// Checks that a statement says this about exactly these two statements.
fn says(
    body: &Connector,
    result: SeenResult,
    (instruction, permit): &(String, String),
) -> Result<(), &'static str> {
    let Seen::Outcome(seen) = &body.seen else {
        return Err("another_kind");
    };
    ensure(seen.result == result, "result_differs")?;
    let same = seen.instruction == Hash::of(instruction.as_bytes())
        && seen.permit == Hash::of(permit.as_bytes());
    ensure(same, "other_order")
}

/// A request with money, its statements and its answer.
type Ordered = (
    crate::subject::Request,
    String,
    (String, String),
    Outcome<Value>,
);

fn ordered(
    rig: &mut Rig<'_>,
    operation: &'static str,
    scenario: Scenario,
) -> Result<Ordered, &'static str> {
    rig.next_minute();
    let request = rig.request(operation);
    let key = rig.key();
    rig.install(&key, scenario);
    let both = rig.statements(&request, &key)?.ok_or("no_money")?;
    let envelope = rig.envelope(&key);
    let out = rig.attempt(&envelope, &request, Some(&both));
    Ok((request, key, both, out))
}

pub(crate) fn e1(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.paying() else {
        return NO_MONEY;
    };
    let rows = [
        (Scenario::Normal, Class::Done, SeenResult::Executed),
        (Scenario::Refuse, Class::Refused, SeenResult::NotExecuted),
        (Scenario::TooMany, Class::Busy, SeenResult::NotExecuted),
        (Scenario::LaterDone, Class::Accepted, SeenResult::Unknown),
        (Scenario::Garbled, Class::Unknown, SeenResult::Unknown),
    ];
    for (scenario, class, result) in rows {
        let (_, key, both, out) = ordered(rig, operation, scenario)?;
        ensure(out.class == class, "class_differs")?;
        let body = stated(rig, &out)?;
        says(&body, result, &both)?;
        let held = crate::external::lock(&rig.system).payment(&key);
        let stands = held.is_some_and(|p| p.stands);
        if result == SeenResult::Executed {
            ensure(stands, "nothing_stands")?;
        } else if result == SeenResult::NotExecuted {
            ensure(!stands, "something_stands")?;
        }
    }
    // Never received: the enquiry proves it late enough.
    let (request, key, both, out) = ordered(rig, operation, Scenario::Silent)?;
    ensure(out.statement.is_none(), "stated_without_message")?;
    let at_ms = rig.now;
    let after = rig.declared(operation)?.not_found_after_ms;
    rig.wait(after.saturating_add(61_000));
    let late = rig.ask(&request, &key, at_ms);
    ensure(late.class == Class::NotSent, "no_proof")?;
    says(&stated(rig, &late)?, SeenResult::NotExecuted, &both)?;
    PASS
}

pub(crate) fn e2(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.paying() else {
        return NO_MONEY;
    };
    let rows = [
        (
            Scenario::SaysRefused,
            Class::Refused,
            SeenResult::NotExecuted,
        ),
        (Scenario::SaysDone, Class::Done, SeenResult::Executed),
        (Scenario::Contradicts, Class::Done, SeenResult::Executed),
        (
            Scenario::OtherReference,
            Class::Unknown,
            SeenResult::Unknown,
        ),
    ];
    for (scenario, class, result) in rows {
        let (request, key, both, out) = ordered(rig, operation, scenario)?;
        ensure(out.class == class, "class_differs")?;
        says(&stated(rig, &out)?, result, &both)?;
        if scenario == Scenario::Contradicts {
            let then = rig.ask(&request, &key, rig.now);
            ensure(then.class == Class::Refused, "enquiry_hidden")?;
            says(&stated(rig, &then)?, SeenResult::NotExecuted, &both)?;
        }
    }
    if rig.manifest.operation("CheckPayee").is_some() {
        let request = rig.request("CheckPayee");
        let key = rig.key();
        rig.install(&key, Scenario::OtherName);
        let out = rig.send(&request, &key)?;
        let body = stated(rig, &out)?;
        let Seen::Payee(seen) = &body.seen else {
            return Err("another_kind");
        };
        let as_told = seen.name_hash == Hash::of(b"Other Person")
            && seen.matched == Match::Exact
            && seen.to_hash == Hash::of(request.account.as_bytes());
        ensure(as_told, "not_what_stood_there")?;
    }
    PASS
}

pub(crate) fn e3(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.enquirable() else {
        return Ok(Done::NotApplicable("enquiry"));
    };
    if !rig.declared(operation)?.value {
        return NO_MONEY;
    }
    let (request, key, both, out) = ordered(rig, operation, Scenario::Normal)?;
    ensure(out.class == Class::Done, "not_done")?;
    let at_ms = rig.now;
    for _ in 0..2 {
        let found = rig.ask(&request, &key, at_ms);
        let body = stated(rig, &found)?;
        says(&body, SeenResult::Executed, &both)?;
        ensure(
            Some(body.external_ref.as_str()) == out.external_ref.as_deref(),
            "other_facts",
        )?;
        rig.wait(1_000);
    }
    PASS
}
