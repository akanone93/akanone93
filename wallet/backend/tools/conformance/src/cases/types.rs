// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Further cases of the types (§12.3): `payment_network`, `core_banking` and
//! `message_delivery`.

use kit_connector::{Class, Detail, Outcome};
use proofs::Word;
use proofs::{Hash, Match, Seen};
use serde_json::{Value, json};
use wallet_sim::Scenario;

use crate::cases::d::SETTLEMENT;
use crate::cases::f::{content, sent, told};
use crate::cases::{Done, PASS, Run, ensure, is};
use crate::external::lock;
use crate::rig::{CURRENCY, Rig};
use crate::subject::{Expect, Request};

const NO_CALLBACKS: Run = Ok(Done::NotApplicable("callbacks"));

fn offers(rig: &Rig<'_>, callback: &str) -> bool {
    rig.manifest.callbacks.iter().any(|c| c.name == callback)
}

fn put(object: &mut Value, name: &str, value: &str) {
    if let Some(fields) = object.as_object_mut() {
        fields.insert(name.to_owned(), value.into());
    }
}

/// A new request of the operation and what became of it.
fn made(
    rig: &mut Rig<'_>,
    request: &Request,
    scenario: Option<Scenario>,
) -> Result<(String, Outcome<Value>), &'static str> {
    rig.next_minute();
    let key = rig.key();
    if let Some(scenario) = scenario {
        rig.install(&key, scenario);
    }
    let out = rig.send(request, &key)?;
    Ok((key, out))
}

/// The fields of a callback of this content as the program reads them.
fn received(
    rig: &mut Rig<'_>,
    name: &str,
    content: &Value,
) -> Result<serde_json::Map<String, Value>, &'static str> {
    let due = sent(rig, name, content);
    let callback = due.first().ok_or("not_sent")?;
    let (named, seen) = told(rig, callback)?;
    ensure(named == name, "other_name")?;
    lock(&rig.system).acknowledge(&callback.id);
    Ok(seen)
}

pub(crate) fn pn1(rig: &mut Rig<'_>) -> Run {
    if !offers(rig, "PaymentReceived") || !offers(rig, "PaymentStatusChanged") {
        return NO_CALLBACKS;
    }
    for finality in ["final", "on_accept", "on_confirmation"] {
        let mut body = content("PaymentReceived");
        put(&mut body, "finality", finality);
        let seen = received(rig, "PaymentReceived", &body)?;
        ensure(
            seen.get("finality") == body.get("finality"),
            "finality_lost",
        )?;
    }
    let confirmed = json!({"external_ref": "IN-1", "state": "confirmed"});
    let seen = received(rig, "PaymentStatusChanged", &confirmed)?;
    ensure(seen.get("state") == confirmed.get("state"), "state_lost")?;
    PASS
}

pub(crate) fn pn2(rig: &mut Rig<'_>) -> Run {
    if !offers(rig, "PaymentReceived") {
        return NO_CALLBACKS;
    }
    let mut body = content("PaymentReceived");
    put(&mut body, "returns_ref", "SIM-0-7");
    let seen = received(rig, "PaymentReceived", &body)?;
    ensure(
        seen.get("returns_ref") == body.get("returns_ref"),
        "return_lost",
    )?;
    PASS
}

pub(crate) fn pn3(rig: &mut Rig<'_>) -> Run {
    let operation = rig.enquirable().ok_or("no_enquiry")?;
    let request = rig.request(operation);
    let key = rig.key();
    let out = rig.ask(&request, &key, rig.now);
    is(
        &out,
        Class::Unknown,
        Some(Detail::NotKnownYet),
        "answered_for_nothing",
    )?;
    ensure(rig.executed() == 0, "created")?;
    PASS
}

pub(crate) fn pn4(rig: &mut Rig<'_>) -> Run {
    if rig.manifest.operation("CheckPayee").is_none() {
        return Ok(Done::NotApplicable("name_check"));
    }
    let results = [
        ("phone:+251000000001", "match", Match::Exact),
        ("phone:+251000009921", "close_match", Match::Close),
        ("phone:+251000009922", "no_match", Match::None),
        ("phone:+251000009923", "not_possible", Match::NotChecked),
    ];
    for (account, result, matched) in results {
        let mut request = rig.request("CheckPayee");
        account.clone_into(&mut request.account);
        let (_, out) = made(rig, &request, None)?;
        ensure(out.class == Class::Done, "not_done")?;
        let body = out.content.as_ref().ok_or("no_content")?;
        ensure(body["result"] == result, "other_result")?;
        let named = body.get("registered_name").and_then(Value::as_str);
        let visible = matches!(result, "match" | "close_match");
        ensure(named.is_some() == visible, "name_shown")?;
        let text = out.statement.as_deref().ok_or("no_statement")?;
        let stated = rig
            .keyring
            .stated(text, rig.now)
            .ok_or("statement_invalid")?;
        let Seen::Payee(seen) = stated.seen else {
            return Err("another_kind");
        };
        let right = seen.matched == matched
            && seen.name_hash == Hash::of(named.unwrap_or_default().as_bytes());
        ensure(right, "statement_differs")?;
    }
    PASS
}

pub(crate) fn pn5(rig: &mut Rig<'_>) -> Run {
    if rig.manifest.operation("RequestReturn").is_none() {
        return Ok(Done::NotApplicable("recall"));
    }
    let answers = [
        (Scenario::Normal, Class::Done),
        (Scenario::Refuse, Class::Refused),
        (Scenario::Silent, Class::Unknown),
    ];
    for (scenario, class) in answers {
        let request = rig.request("RequestReturn");
        let (_, out) = made(rig, &request, Some(scenario))?;
        ensure(out.class == class, "recall_answer")?;
    }
    PASS
}

const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";

fn hold(rig: &mut Rig<'_>, hold_ref: Option<&str>) -> Result<String, &'static str> {
    let mut request = rig.request("PlaceHold");
    let until = rig.now.saturating_add(3_600_000);
    let mut fields = json!({"hold_amt": 5_000, "hold_ccy": CURRENCY,
        "movement": MOVEMENT, "until": until});
    if let Some(prolonged) = hold_ref {
        put(&mut fields, "hold_ref", prolonged);
    }
    request.fields = fields.as_object().cloned().ok_or("no_fields")?;
    let (_, out) = made(rig, &request, None)?;
    ensure(out.class == Class::Done, "hold_not_placed")?;
    let text = out.statement.as_deref().ok_or("no_statement")?;
    let stated = rig
        .keyring
        .stated(text, rig.now)
        .ok_or("statement_invalid")?;
    let Seen::Hold(seen) = stated.seen else {
        return Err("another_kind");
    };
    let right = seen.account.as_str() == request.account
        && seen.amount.minor_units() == 5_000
        && seen.until.as_millis() >= until
        && seen.movement.write() == MOVEMENT;
    ensure(right, "statement_differs")?;
    let placed = out.content.as_ref().and_then(|c| c["hold_ref"].as_str());
    placed.map(str::to_owned).ok_or("no_hold_ref")
}

pub(crate) fn cb1(rig: &mut Rig<'_>) -> Run {
    if rig.manifest.feature("holds") == Some("none") {
        return Ok(Done::NotApplicable("holds"));
    }
    let placed = hold(rig, None)?;
    let prolonged = hold(rig, Some(&placed))?;
    let mut transfer = rig.request("CreateTransfer");
    transfer
        .fields
        .insert("hold_ref".to_owned(), prolonged.into());
    let (_, out) = made(rig, &transfer, None)?;
    ensure(out.class == Class::Done, "transfer_not_done")?;
    let second = hold(rig, None)?;
    let mut release = rig.request("ReleaseHold");
    release.fields.insert("hold_ref".to_owned(), second.into());
    let before = lock(&rig.system).holds();
    let (_, out) = made(rig, &release, None)?;
    ensure(out.class == Class::Done, "not_released")?;
    let after = lock(&rig.system).holds();
    ensure(after.saturating_add(1) == before, "hold_stands")?;
    PASS
}

pub(crate) fn cb2(rig: &mut Rig<'_>) -> Run {
    if rig.manifest.operation("FindCustomer").is_none() {
        return Ok(Done::NotApplicable("search_by"));
    }
    let request = rig.request("FindCustomer");
    let (_, out) = made(rig, &request, None)?;
    ensure(out.class == Class::Done, "not_done")?;
    let found = out
        .content
        .as_ref()
        .and_then(|c| c["candidates"].as_array());
    let found = found.ok_or("no_candidates")?;
    let little = found.iter().all(|c| {
        let permitted = ["customer_ref", "state", "birth_date_matches"];
        c.as_object()
            .is_some_and(|c| c.keys().all(|k| permitted.contains(&k.as_str())))
    });
    ensure(little, "more_than_asked_for")?;
    PASS
}

pub(crate) fn cb3(rig: &mut Rig<'_>) -> Run {
    let all = rig.manifest.files.iter();
    let kind = all
        .filter(|f| f.0 == "account_statement")
        .map(|f| f.0)
        .next();
    let Some(kind) = kind else {
        return Ok(Done::NotApplicable("files"));
    };
    let mut keys = Vec::new();
    for _ in 0..3 {
        let request = rig.request("CreateTransfer");
        keys.push(made(rig, &request, None)?.0);
    }
    let bytes = lock(&rig.system).statement(1, CURRENCY);
    let expect = Expect {
        account: SETTLEMENT.to_owned(),
        currency: CURRENCY.to_owned(),
        previous: 0,
    };
    let read = rig.subject.read_file(kind, &bytes, &expect);
    let (_, lines) = read.map_err(|_| "statement_refused")?;
    let once = keys.iter().all(|key| {
        let entries = lines
            .iter()
            .filter(|l| l.request_key.as_deref() == Some(key));
        entries.count() == 1
    });
    ensure(once && lines.len() == keys.len(), "not_exactly_once")?;
    PASS
}

fn message(rig: &mut Rig<'_>) -> Request {
    let mut request = rig.request("Send");
    request
        .fields
        .insert("text".to_owned(), "Your code is 493817".into());
    request
        .fields
        .insert("contains_code".to_owned(), true.into());
    request
}

pub(crate) fn md1(rig: &mut Rig<'_>) -> Run {
    let request = message(rig);
    let (_, out) = made(rig, &request, None)?;
    ensure(out.class == Class::Done, "not_done")?;
    let mut kept: Vec<String> = rig.subject.log();
    kept.extend(out.record.map(|r| r.masked));
    let originals = rig.gate.originals();
    kept.extend(
        originals
            .iter()
            .map(|o| String::from_utf8_lossy(o).into_owned()),
    );
    ensure(!kept.iter().any(|k| k.contains("493817")), "code_stored")?;
    rig.restart()?;
    ensure(rig.arrived() == 1, "repeated_after_restart")?;
    PASS
}

pub(crate) fn md2(rig: &mut Rig<'_>) -> Run {
    if !offers(rig, "DeliveryReported") {
        return NO_CALLBACKS;
    }
    let mut last: Option<(u64, Value)> = None;
    for (at, state) in [(3, "delivered"), (1, "queued"), (2, "sent")] {
        let body = json!({"external_ref": "SMS-2", "state": state, "at": at});
        let seen = received(rig, "DeliveryReported", &body)?;
        let at = seen.get("at").and_then(Value::as_u64).ok_or("time_lost")?;
        if last.as_ref().is_none_or(|l| at > l.0) {
            last = Some((at, seen.get("state").cloned().ok_or("state_lost")?));
        }
    }
    ensure(last.is_some_and(|l| l.1 == "delivered"), "wrong_last_state")?;
    PASS
}

pub(crate) fn md3(rig: &mut Rig<'_>) -> Run {
    let mut request = message(rig);
    "phone:+251000009921".clone_into(&mut request.account);
    let (_, out) = made(rig, &request, None)?;
    ensure(out.class == Class::Refused, "not_refused")?;
    ensure(rig.executed() == 0, "handed_over")?;
    PASS
}
