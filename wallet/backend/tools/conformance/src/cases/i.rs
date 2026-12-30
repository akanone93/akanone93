// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! I. Operation.

use kit_connector::{Class, Detail};
use serde_json::Value;
use wallet_sim::Scenario;

use crate::cases::{PASS, Run, Stopwatch, ensure, is};
use crate::external::lock;
use crate::gate::CredentialAction;
use crate::rig::Rig;
use crate::subject::Request;

pub(crate) fn i1(rig: &mut Rig<'_>) -> Run {
    for state in ["ok", "limited", "down", "ok"] {
        lock(&rig.system).set_state(state);
        for _ in 0..50 {
            let health = rig.subject.health(true, rig.now, &mut *rig.gate);
            ensure(health.state == state, "other_state")?;
            rig.wait(100);
        }
    }
    let held = lock(&rig.system).holds();
    ensure(rig.executed() == 0 && held == 0, "something_created")?;
    PASS
}

/// Time between two requests that stays within the number for a minute.
fn step(rig: &Rig<'_>, operation: &str) -> Result<u64, &'static str> {
    let per_minute = u64::from(rig.declared(operation)?.per_minute);
    Ok(60_000_u64
        .checked_div(per_minute)
        .unwrap_or(0)
        .saturating_add(1))
}

pub(crate) fn i2(rig: &mut Rig<'_>) -> Run {
    let operation = rig.enquirable().ok_or("no_enquiry")?;
    let pause = step(rig, operation)?;
    let mut sent: Vec<(Request, String, u64)> = Vec::new();
    for number in 0..100_u32 {
        let request = rig.request(operation);
        let key = rig.key();
        if number % 3 == 0 {
            rig.install(&key, Scenario::LoseAnswer);
        } else if number % 5 == 0 {
            rig.install(&key, Scenario::Silent);
        }
        let at_ms = rig.now;
        rig.send(&request, &key)?;
        sent.push((request, key, at_ms));
        rig.wait(pause);
    }
    rig.restart()?;
    rig.wait(600_000);
    let mut done = 0_usize;
    for (request, key, at_ms) in &sent {
        let out = rig.ask(request, key, *at_ms);
        let ended = matches!(out.class, Class::Done | Class::Refused | Class::Unknown)
            || out.detail == Some(Detail::NotKnown);
        ensure(ended, "not_ended")?;
        let stands = lock(&rig.system).payment(key).is_some_and(|p| p.stands);
        ensure(stands == (out.class == Class::Done), "missing_or_double")?;
        done = done.saturating_add(usize::from(out.class == Class::Done));
    }
    ensure(done == rig.executed(), "missing_or_double")?;
    PASS
}

fn change(rig: &mut Rig<'_>, action: CredentialAction) {
    // The external system takes what the gate holds.
    let held = rig.gate.credential(action);
    lock(&rig.system).demand(held);
}

pub(crate) fn i3(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let pause = step(rig, operation)?;
    let next = format!("{}-next", rig.credential);
    let steps = [
        None,
        Some(CredentialAction::Prepare(next)),
        Some(CredentialAction::Switch),
        Some(CredentialAction::TakeBack),
        Some(CredentialAction::Switch),
        Some(CredentialAction::End),
    ];
    for action in steps {
        if let Some(action) = action {
            change(rig, action);
        }
        for _ in 0..5 {
            let request = rig.request(operation);
            let key = rig.key();
            let out = rig.send(&request, &key)?;
            ensure(out.class == Class::Done, "refused_by_change")?;
            rig.wait(pause);
        }
    }
    PASS
}

pub(crate) fn i4(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let per_minute = rig.declared(operation)?.per_minute;
    let mut times = Vec::new();
    for _ in 0..10 {
        rig.next_minute();
        for _ in 0..per_minute {
            let request = rig.request(operation);
            let key = rig.key();
            let both = rig.statements(&request, &key)?;
            let envelope = rig.envelope(&key);
            let watch = Stopwatch::start();
            let out = rig.attempt(&envelope, &request, both.as_ref());
            times.push(watch.micros());
            ensure(out.class == Class::Done, "request_lost")?;
        }
    }
    times.sort_unstable();
    let p95 = times
        .get(times.len().saturating_mul(95) / 100)
        .ok_or("nothing_measured")?;
    ensure(*p95 <= 20_000, "too_slow")?;
    PASS
}

pub(crate) fn i5(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let mut request = rig.request(operation);
    let field = ("unheard_of".to_owned(), Value::from("zz-unheard"));
    request.fields.insert(field.0, field.1);
    let key = rig.key();
    let out = rig.send(&request, &key)?;
    ensure(out.class == Class::Done, "unknown_field_refused")?;
    let arrivals = lock(&rig.system).arrivals();
    let passed = arrivals
        .iter()
        .any(|a| String::from_utf8_lossy(&a.bytes).contains("zz-unheard"));
    ensure(!passed, "unknown_field_passed_on")?;
    if let Some(operation) = rig.paying() {
        let request = rig.request(operation);
        let key = rig.key();
        let both = rig.statements(&request, &key)?.ok_or("no_money")?;
        let widened = rig.keyring.widened(&both.1).ok_or("cannot_widen")?;
        let envelope = rig.envelope(&key);
        let before = rig.arrived();
        let out = rig.attempt(&envelope, &request, Some(&(both.0, widened)));
        let refused = Some(Detail::PermitInvalid);
        is(&out, Class::NotSent, refused, "unknown_member_taken")?;
        ensure(rig.arrived() == before, "something_arrived")?;
    }
    PASS
}
