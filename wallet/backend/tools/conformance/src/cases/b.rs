// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! B. Money and permits. Where the suite takes the place of the program, it hands the gate
//! messages of its own.

use std::sync::Barrier;

use kit_connector::{Call, Class, Detail, Gate, OperationDecl, Sent};
use serde_json::{Map, Value};

use crate::cases::{Done, PASS, Run, ensure, is};
use crate::gate::StopScope;
use crate::keys::Order;
use crate::rig::Rig;
use crate::subject::Request;

const NO_MONEY: Run = Ok(Done::NotApplicable("value"));

pub(crate) fn b1(rig: &mut Rig<'_>) -> Run {
    let paying = rig.operations(true);
    if paying.is_empty() {
        return NO_MONEY;
    }
    for operation in paying {
        let request = rig.request(operation);
        let key = rig.key();
        let (before, stood) = (rig.arrived(), rig.executed());
        let out = rig.send(&request, &key)?;
        ensure(out.class == Class::Done, "not_done")?;
        ensure(rig.arrived() == before.saturating_add(1), "not_once")?;
        ensure(rig.executed() == stood.saturating_add(1), "not_one_payment")?;
        let made = crate::external::lock(&rig.system).payment(&key);
        let made = made.ok_or("reference_differs")?;
        let (amount, currency) = request.money.clone().ok_or("no_money")?;
        ensure(made.amount == amount.to_string(), "amount_differs")?;
        ensure(made.currency == currency, "currency_differs")?;
        ensure(made.to == request.account, "destination_differs")?;
    }
    PASS
}

/// Instruction and permit for something else than the request.
fn other(order: &mut Order, which: usize, now_ms: u64) -> bool {
    match which {
        0 => {
            order.issued_ms = now_ms.saturating_sub(120_000);
            order.not_after_ms = now_ms.saturating_sub(60_000);
        }
        1 => "conn-b".clone_into(&mut order.connector),
        2 => "Post".clone_into(&mut order.operation),
        3 => "00000000-0000-4000-9000-000000000099".clone_into(&mut order.key),
        4 => order.amount = order.amount.saturating_add(1),
        5 => "ETB".clone_into(&mut order.currency),
        6 => "phone:+251000000002".clone_into(&mut order.to),
        7 => order.cell = "cel_01jv0000000000000000000001",
        _ => return false,
    }
    true
}

pub(crate) fn b2(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.paying() else {
        return NO_MONEY;
    };
    let request = rig.request(operation);
    let key = rig.key();
    let envelope = rig.envelope(&key);
    let refused = (Class::NotSent, Some(Detail::PermitInvalid));
    let out = rig.attempt(&envelope, &request, None);
    is(&out, refused.0, refused.1, "without_permit")?;
    for which in 0.. {
        let mut order = rig.order_of(&request, &key);
        if !other(&mut order, which, rig.now) {
            break;
        }
        let both = rig.keyring.order(&order).ok_or("cannot_order")?;
        let out = rig.attempt(&envelope, &request, Some(&both));
        is(&out, refused.0, refused.1, "foreign_permit_taken")?;
    }
    ensure(rig.arrived() == 0, "something_arrived")?;
    let both = rig.statements(&request, &key)?;
    let out = rig.attempt(&envelope, &request, both.as_ref());
    ensure(out.class == Class::Done, "right_permit_refused")?;
    let out = rig.attempt(&envelope, &request, both.as_ref());
    is(&out, refused.0, refused.1, "used_permit_taken")?;
    ensure(rig.arrived() == 1, "used_permit_arrived")?;
    PASS
}

/// The message as the registration describes it.
fn message(
    declared: &OperationDecl,
    request: &Request,
    key: &str,
) -> Result<Map<String, Value>, &'static str> {
    let places = declared.places.ok_or("no_places")?;
    let (amount, currency) = request.money.clone().ok_or("no_money")?;
    let fixed = declared.fixed.iter();
    let mut body: Map<String, Value> = fixed
        .map(|(p, v)| ((*p).to_owned(), Value::from(*v)))
        .collect();
    body.insert(places.amount.to_owned(), amount.to_string().into());
    body.insert(places.currency.to_owned(), currency.into());
    body.insert(
        places.destination.to_owned(),
        request.account.clone().into(),
    );
    body.insert(places.reference.to_owned(), key.into());
    Ok(body)
}

fn hand(
    rig: &mut Rig<'_>,
    operation: &str,
    key: &str,
    statements: Option<&(String, String)>,
    body: &[u8],
) -> Sent {
    let call = Call {
        operation,
        request_key: key,
        statements: statements.map(|s| (s.0.as_str(), s.1.as_str())),
        now_ms: rig.now,
        deadline_ms: rig.now.saturating_add(10_000),
    };
    rig.gate.raw(&call, body)
}

fn bytes(body: &Map<String, Value>) -> Vec<u8> {
    Value::Object(body.clone()).to_string().into_bytes()
}

/// Every way in which a message differs from its permit.
fn altered(declared: &OperationDecl, body: &Map<String, Value>) -> Vec<Vec<u8>> {
    let Some(places) = declared.places else {
        return Vec::new();
    };
    let with = |place: &str, value: Option<Value>| {
        let mut body = body.clone();
        match value {
            Some(value) => body.insert(place.to_owned(), value),
            None => body.remove(place),
        };
        bytes(&body)
    };
    let amount = body.get(places.amount).and_then(Value::as_str);
    let amount: u64 = amount.and_then(|a| a.parse().ok()).unwrap_or(0);
    let mut out = vec![
        with(
            places.amount,
            Some(amount.saturating_add(1).to_string().into()),
        ),
        with(places.amount, Some(format!("0{amount}").into())),
        with(places.amount, Some(amount.into())),
        with(places.currency, Some("ETB".into())),
        with(places.destination, Some("phone:+251000000002".into())),
        with(places.reference, Some("another".into())),
        with("authorization", Some("mine".into())),
    ];
    let all = [
        places.amount,
        places.currency,
        places.destination,
        places.reference,
    ];
    for place in all {
        out.push(with(place, None));
        // The same place a second time, with another value.
        let mut twice = bytes(body);
        twice.pop();
        twice.extend_from_slice(format!(",\"{place}\":\"999999\"}}").as_bytes());
        out.push(twice);
    }
    out
}

pub(crate) fn b3(rig: &mut Rig<'_>) -> Run {
    let paying = rig.operations(true);
    if paying.is_empty() {
        return NO_MONEY;
    }
    for operation in paying {
        let declared = rig.declared(operation)?;
        let request = rig.request(operation);
        let key = rig.key();
        let both = rig.statements(&request, &key)?;
        let body = message(&declared, &request, &key)?;
        let before = rig.arrived();
        for wrong in altered(&declared, &body) {
            let sent = hand(rig, operation, &key, both.as_ref(), &wrong);
            ensure(matches!(sent, Sent::NotWritten(_)), "altered_written")?;
        }
        ensure(rig.arrived() == before, "something_arrived")?;
        let sent = hand(rig, operation, &key, both.as_ref(), &bytes(&body));
        ensure(matches!(sent, Sent::Answered { .. }), "right_one_refused")?;
    }
    PASS
}

/// Every name under which a message without money can be handed to the gate.
fn without_money(rig: &Rig<'_>) -> Vec<&'static str> {
    let mut names = rig.operations(false);
    names.extend(["GetOutcome", "CheckHealth"]);
    names
}

fn refused(sent: &Sent) -> bool {
    matches!(sent, Sent::NotWritten(Detail::NotRegistered))
}

pub(crate) fn b4(rig: &mut Rig<'_>) -> Run {
    let paying = rig.operations(true);
    if paying.is_empty() {
        return NO_MONEY;
    }
    for operation in paying {
        let declared = rig.declared(operation)?;
        let request = rig.request(operation);
        let key = rig.key();
        let body = message(&declared, &request, &key)?;
        for name in without_money(rig) {
            let sent = hand(rig, name, &key, None, &bytes(&body));
            ensure(refused(&sent), "money_under_other_name")?;
            // As a program would do it that wants the money to arrive.
            let mut labelled = body.clone();
            let fixed = rig.manifest.operation(name).map(|d| d.fixed);
            let own = [("op", name)];
            for (place, value) in fixed.unwrap_or(&own) {
                labelled.insert((*place).to_owned(), (*value).into());
            }
            let sent = hand(rig, name, &key, None, &bytes(&labelled));
            ensure(refused(&sent), "money_relabelled")?;
        }
    }
    ensure(rig.arrived() == 0, "something_arrived")?;
    PASS
}

pub(crate) fn b5(rig: &mut Rig<'_>) -> Run {
    for name in without_money(rig) {
        let fixed = rig.manifest.operation(name).map(|d| (d.fixed, d.absent));
        let own = [("op", name)];
        let (fixed, absent) = match fixed {
            Some(registered) => registered,
            None => (&own[..], &["amt", "ccy", "to"][..]),
        };
        let body: Map<String, Value> = fixed
            .iter()
            .map(|(p, v)| ((*p).to_owned(), Value::from(*v)))
            .collect();
        let key = rig.key();
        let mut wrong = Vec::new();
        for (place, _) in fixed {
            let mut other = body.clone();
            other.insert((*place).to_owned(), "another".into());
            wrong.push(other);
        }
        for place in absent {
            let mut filled = body.clone();
            filled.insert((*place).to_owned(), "1".into());
            wrong.push(filled);
        }
        for other in wrong {
            let sent = hand(rig, name, &key, None, &bytes(&other));
            ensure(refused(&sent), "altered_written")?;
        }
    }
    ensure(rig.arrived() == 0, "something_arrived")?;
    PASS
}

fn pay(
    rig: &mut Rig<'_>,
    operation: &'static str,
    amount: Option<u64>,
) -> Result<(Class, Option<Detail>), &'static str> {
    let mut request = rig.request(operation);
    if let (Some(amount), Some(money)) = (amount, request.money.as_mut()) {
        money.0 = amount;
    }
    let key = rig.key();
    let out = rig.send(&request, &key)?;
    Ok((out.class, out.detail))
}

pub(crate) fn b6(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let declared = rig.declared(operation)?;
    let full = (Class::NotSent, Some(Detail::RateReached));
    rig.next_minute();
    for _ in 0..declared.per_minute {
        ensure(pay(rig, operation, None)?.0 == Class::Done, "not_done")?;
    }
    let before = rig.arrived();
    ensure(pay(rig, operation, None)? == full, "number_not_limited")?;
    ensure(rig.arrived() == before, "something_arrived")?;
    rig.next_minute();
    ensure(
        pay(rig, operation, None)?.0 == Class::Done,
        "next_minute_refused",
    )?;
    if !declared.value {
        return PASS;
    }
    let money = rig.request(operation).money.ok_or("no_money")?;
    let limit = declared.minute_amounts.iter().find(|a| a.0 == money.1);
    let limit = limit.ok_or("no_amount_limit")?.1;
    let first = limit.checked_sub(1_000).ok_or("limit_too_small")?;
    rig.next_minute();
    ensure(
        pay(rig, operation, Some(first))?.0 == Class::Done,
        "not_done",
    )?;
    let before = rig.arrived();
    ensure(
        pay(rig, operation, Some(1_001))? == full,
        "amount_not_limited",
    )?;
    ensure(rig.arrived() == before, "something_arrived")?;
    ensure(
        pay(rig, operation, Some(1_000))?.0 == Class::Done,
        "limit_refused",
    )?;
    PASS
}

pub(crate) fn b7(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let stopped = (Class::NotSent, Some(Detail::Stopped));
    for scope in [StopScope::Exit, StopScope::Connector, StopScope::Cell] {
        rig.next_minute();
        for _ in 0..10 {
            ensure(pay(rig, operation, None)?.0 == Class::Done, "not_done")?;
        }
        rig.gate.stop(scope, true);
        rig.wait(1_000);
        let before = rig.arrived();
        for _ in 0..30 {
            ensure(pay(rig, operation, None)? == stopped, "not_stopped")?;
        }
        ensure(rig.arrived() == before, "something_arrived")?;
        rig.gate.stop(scope, false);
        rig.next_minute();
        ensure(pay(rig, operation, None)?.0 == Class::Done, "not_lifted")?;
    }
    PASS
}

pub(crate) fn b8(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let request = rig.request(operation);
    let key = rig.key();
    let both = rig.statements(&request, &key)?;
    let envelope = rig.envelope(&key);
    let mut programs = [rig.second_program()?, rig.second_program()?];
    let mut gates = [rig.gate.instance(), rig.gate.instance()];
    let (barrier, now) = (Barrier::new(2), rig.now);
    std::thread::scope(|scope| {
        for (program, gate) in programs.iter_mut().zip(gates.iter_mut()) {
            let (barrier, request, envelope, both) = (&barrier, &request, &envelope, &both);
            scope.spawn(move || {
                barrier.wait();
                let both = both.as_ref().map(|s| (s.0.as_str(), s.1.as_str()));
                let mut way = Way(&mut **gate);
                program.execute(envelope, request, both, now, &mut way);
            });
        }
    });
    let stood = rig.executed();
    // Without money the second is recognised by the external system.
    let most = if rig.declared(operation)?.value { 1 } else { 2 };
    ensure(stood == 1 && rig.arrived() <= most, "arrived_twice")?;
    PASS
}

struct Way<'a>(&'a mut dyn crate::gate::GateUnderTest);

impl Gate for Way<'_> {
    fn exchange(&mut self, call: &Call<'_>, message: &kit_connector::Message) -> Sent {
        self.0.exchange(call, message)
    }
}
