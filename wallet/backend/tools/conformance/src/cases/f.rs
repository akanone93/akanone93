// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! F. Callbacks. The suite plays the parts `callback` and `connector`.

use kit_connector::{CallbackRead, RawCallback};
use serde_json::{Map, Value, json};
use wallet_sim::{Callback, Scenario, redelivery_ms};

use crate::cases::{Done, PASS, Run, Stopwatch, ensure};
use crate::external::lock;
use crate::rig::Rig;

const NONE: Run = Ok(Done::NotApplicable("callbacks"));

/// Every field that a callback of this name carries.
pub(crate) fn content(name: &str) -> Value {
    match name {
        "PaymentReceived" => json!({"external_ref": "IN-1", "amt": "5000", "ccy": "XAF",
            "payer_account": "phone:+251000000002", "payee_account": "phone:+251000000003",
            "finality": "final"}),
        "PayeeCheckRequested" => json!({"external_ref": "ASK-1",
            "account": "phone:+251000000003", "asking_participant": "BANK-1"}),
        "DeliveryReported" => json!({"external_ref": "SMS-1", "state": "delivered", "at": 2}),
        _ => json!({"external_ref": "OUT-1", "state": "settled", "amt": "5000",
            "ccy": "XAF", "at": 2}),
    }
}

/// Lets the external system send and gives what arrived at the part `callback`.
pub(crate) fn sent(rig: &mut Rig<'_>, name: &str, content: &Value) -> Vec<Callback> {
    lock(&rig.system).send_callback(name, content);
    rig.wait(1)
}

pub(crate) fn read(rig: &Rig<'_>, callback: &Callback) -> CallbackRead {
    rig.subject.read_callback(&Rig::raw(callback, rig.now))
}

/// The one thing that a genuine message reports.
pub(crate) fn told(
    rig: &Rig<'_>,
    callback: &Callback,
) -> Result<(String, Map<String, Value>), &'static str> {
    let read = read(rig, callback);
    ensure(read.sender_proven, "genuine_refused")?;
    ensure(
        read.message_id.as_deref() == Some(&*callback.id),
        "other_id",
    )?;
    let seen = read.callbacks.first().ok_or("nothing_read")?;
    Ok((seen.name.clone(), seen.content.clone()))
}

fn stored(rig: &mut Rig<'_>, id: &str) {
    lock(&rig.system).acknowledge(id);
}

pub(crate) fn f1(rig: &mut Rig<'_>) -> Run {
    let names: Vec<&str> = rig.manifest.callbacks.iter().map(|c| c.name).collect();
    if names.is_empty() {
        return NONE;
    }
    for name in names {
        let wanted = content(name);
        let due = sent(rig, name, &wanted);
        let callback = due.first().ok_or("not_sent")?;
        let (label, arrived) = told(rig, callback)?;
        ensure(label == name, "other_name")?;
        let fields = wanted.as_object().ok_or("no_content")?;
        ensure(
            fields.iter().all(|(k, v)| arrived.get(k) == Some(v)),
            "field_lost",
        )?;
        // Not acknowledged: it comes again. Stored: it does not.
        let again = rig.wait(redelivery_ms());
        ensure(
            again.iter().any(|c| c.id == callback.id),
            "acknowledged_early",
        )?;
        stored(rig, &callback.id);
        ensure(rig.wait(redelivery_ms()).is_empty(), "sent_after_stored")?;
    }
    PASS
}

/// The same message as an attacker would change it.
fn forged(genuine: &RawCallback) -> Vec<RawCallback> {
    let header = |name: &str, value: Option<&str>| {
        let mut raw = genuine.clone();
        raw.headers.retain(|h| h.0 != name);
        raw.headers
            .extend(value.map(|v| (name.to_owned(), v.to_owned())));
        raw
    };
    let mut changed = genuine.clone();
    if let Some(byte) = changed.body.get_mut(5) {
        *byte ^= 1;
    }
    let mut old = genuine.clone();
    old.received_at_ms = old.received_at_ms.saturating_add(600_000);
    let mut twice = genuine.clone();
    twice.headers.extend(genuine.headers.clone());
    vec![
        header("x-signature", None),
        header("x-signature", Some(&"0".repeat(64))),
        header("x-message-id", Some("MSG-999")),
        header("x-time", Some("1")),
        header("x-algorithm", Some("none")),
        changed,
        old,
        twice,
    ]
}

pub(crate) fn f2(rig: &mut Rig<'_>) -> Run {
    let Some(name) = rig.manifest.callbacks.first().map(|c| c.name) else {
        return NONE;
    };
    let due = sent(rig, name, &content(name));
    let callback = due.first().ok_or("not_sent")?;
    let genuine = Rig::raw(callback, rig.now);
    for raw in forged(&genuine) {
        let read = rig.subject.read_callback(&raw);
        let nothing = !read.sender_proven && read.callbacks.is_empty();
        ensure(nothing, "forged_taken")?;
    }
    // A repeat is recognised by the part `connector` from the signed ID.
    let (once, twice) = (read(rig, callback), read(rig, callback));
    ensure(once.message_id.is_some(), "no_id")?;
    ensure(once.message_id == twice.message_id, "repeat_not_recognised")?;
    PASS
}

pub(crate) fn f3(rig: &mut Rig<'_>) -> Run {
    let Some(name) = rig.manifest.callbacks.first().map(|c| c.name) else {
        return NONE;
    };
    if let Some(operation) = rig.enquirable() {
        let request = rig.request(operation);
        let key = rig.key();
        rig.install(&key, Scenario::RepeatCallback);
        rig.send(&request, &key)?;
        let due = rig.wait(1);
        ensure(due.len() == 3, "not_repeated")?;
        let mut facts = Vec::new();
        for callback in &due {
            facts.push(told(rig, callback)?);
            stored(rig, &callback.id);
        }
        facts.dedup();
        ensure(facts.len() == 1 && rig.executed() == 1, "not_one_effect")?;
    }
    // The later state comes first; the time in the message puts them in order.
    let mut last: Option<(u64, Value)> = None;
    for (at, state) in [(2, "settled"), (1, "sent")] {
        let body = json!({"external_ref": "OUT-9", "state": state, "at": at});
        let due = sent(rig, name, &body);
        let callback = due.first().ok_or("not_sent")?;
        let (_, seen) = told(rig, callback)?;
        stored(rig, &callback.id);
        let at = seen.get("at").and_then(Value::as_u64).ok_or("time_lost")?;
        let state = seen.get("state").cloned().ok_or("state_lost")?;
        if last.as_ref().is_none_or(|l| at > l.0) {
            last = Some((at, state));
        }
    }
    ensure(last.is_some_and(|l| l.1 == "settled"), "wrong_last_state")?;
    PASS
}

pub(crate) fn f4(rig: &mut Rig<'_>) -> Run {
    let Some(name) = rig.manifest.callbacks.first().map(|c| c.name) else {
        return NONE;
    };
    let due = sent(rig, name, &content(name));
    let id = due.first().ok_or("not_sent")?.id.clone();
    for _ in 0..3 {
        let again = rig.wait(redelivery_ms());
        let callback = again.iter().find(|c| c.id == id).ok_or("not_sent_again")?;
        told(rig, callback)?;
    }
    PASS
}

pub(crate) fn f5(rig: &mut Rig<'_>) -> Run {
    let all = rig.manifest.callbacks.iter();
    let waiting = all
        .into_iter()
        .find_map(|c| Some((c.name, c.answer_within_ms?)));
    let Some((name, within)) = waiting else {
        return Ok(Done::NotApplicable("answer_within"));
    };
    let due = sent(rig, name, &content(name));
    let watch = Stopwatch::start();
    told(rig, due.first().ok_or("not_sent")?)?;
    // The owner is silent: the answer that the type names for this.
    let answer = rig.subject.write_answer(name, &Map::new());
    let (status, body) = answer.ok_or("no_answer")?;
    let body: Value = serde_json::from_slice(&body).map_err(|_| "answer_unreadable")?;
    let named = body.get("result").and_then(Value::as_str) == Some("not_possible");
    ensure(status == 200 && named, "other_answer")?;
    ensure(watch.micros() / 1_000 < u128::from(within), "too_late")?;
    PASS
}
