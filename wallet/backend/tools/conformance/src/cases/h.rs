// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! H. Foreign data: the limits of §8.4, hostile content and changed copies.

use kit_connector::{ANSWER_BYTES, Class, DEPTH, ELEMENTS, LIST, Outcome, TEXT_BYTES};
use proofs::{Seen, SeenResult};
use serde_json::{Map, Value, json};
use wallet_sim::Scenario;

use crate::cases::d::SETTLEMENT;
use crate::cases::f::{content, read, sent};
use crate::cases::{PASS, Run, Stopwatch, ensure};
use crate::external::lock;
use crate::rig::{CURRENCY, Rig};
use crate::subject::{Expect, Request};

/// The longest a program may take to read (§8.4).
const READ_MICROS: u128 = 2_000_000;
/// The longest callback.
const CALLBACK_BYTES: usize = 1 << 20;

struct Asked {
    request: Request,
    key: String,
}

fn asked(rig: &mut Rig<'_>, operation: &'static str) -> Asked {
    rig.next_minute();
    Asked {
        request: rig.request(operation),
        key: rig.key(),
    }
}

/// An answer of the external system that says done for this request.
fn done(rig: &Rig<'_>, asked: &Asked) -> Map<String, Value> {
    let money = asked.request.money.clone();
    let (amount, currency) = money.unwrap_or((0, CURRENCY.to_owned()));
    let payment = (amount, currency.as_str(), asked.request.account.as_str());
    let answer = lock(&rig.system).answer_about("OK", payment, &asked.key);
    let mut answer = answer.as_object().cloned().unwrap_or_default();
    if asked.request.money.is_none() {
        for money in ["amt", "ccy", "to"] {
            answer.remove(money);
        }
    }
    answer
}

/// Sends the request and lets the external system answer with these bytes.
fn met(rig: &mut Rig<'_>, asked: &Asked, bytes: &[u8]) -> Result<Outcome<Value>, &'static str> {
    lock(&rig.system).force(200, bytes);
    let watch = Stopwatch::start();
    let out = rig.send(&asked.request, &asked.key)?;
    ensure(watch.micros() < READ_MICROS, "too_slow")?;
    Ok(out)
}

/// Whether the program still works.
fn undisturbed(rig: &mut Rig<'_>, operation: &'static str) -> Result<(), &'static str> {
    let asked = asked(rig, operation);
    let out = rig.send(&asked.request, &asked.key)?;
    ensure(out.class == Class::Done, "other_call_disturbed")
}

/// Pads an object with texts until it has exactly `size` bytes.
fn padded(mut body: Map<String, Value>, size: usize) -> Vec<u8> {
    body.insert("pad".to_owned(), json!([]));
    let mut left = size.saturating_sub(Value::Object(body.clone()).to_string().len());
    let mut texts = Vec::new();
    while left > 0 {
        let overhead = if texts.is_empty() { 2 } else { 3 };
        let mut length = left.saturating_sub(overhead).min(TEXT_BYTES);
        // Never leave a rest that is too small for one more text.
        let rest = left.saturating_sub(overhead.saturating_add(length));
        if rest > 0 && rest < 3 {
            length = length.saturating_sub(3);
        }
        texts.push(Value::from("a".repeat(length)));
        left = left.saturating_sub(overhead.saturating_add(length));
    }
    body.insert("pad".to_owned(), texts.into());
    Value::Object(body).to_string().into_bytes()
}

fn with_pad(body: &Map<String, Value>, pad: Value) -> Vec<u8> {
    let mut body = body.clone();
    body.insert("pad".to_owned(), pad);
    Value::Object(body).to_string().into_bytes()
}

/// Lists in a list so that the whole message has exactly `total` values.
fn many(body: &Map<String, Value>, total: usize) -> Vec<u8> {
    // The object, its members and the outer list of the padding.
    let mut left = total.saturating_sub(body.len().saturating_add(2));
    let mut lists = Vec::new();
    while left > 0 {
        let length = left.saturating_sub(1).min(LIST);
        lists.push(Value::from(vec![1; length]));
        left = left.saturating_sub(length.saturating_add(1));
    }
    with_pad(body, lists.into())
}

fn nested(body: &Map<String, Value>, depth: usize) -> Vec<u8> {
    // The object itself is the first level.
    let pad = (2..depth).fold(json!([]), |inner, _| json!([inner]));
    with_pad(body, pad)
}

/// Each limit, reached and exceeded by one.
fn at_limit(body: &Map<String, Value>, limit: usize, over: usize) -> Vec<u8> {
    match limit {
        0 => padded(body.clone(), ANSWER_BYTES.saturating_add(over)),
        1 => nested(body, DEPTH.saturating_add(over)),
        2 => many(body, ELEMENTS.saturating_add(over)),
        3 => with_pad(body, vec![1; LIST.saturating_add(over)].into()),
        _ => with_pad(body, "a".repeat(TEXT_BYTES.saturating_add(over)).into()),
    }
}

fn callback_limit(rig: &mut Rig<'_>) -> Result<(), &'static str> {
    let Some(name) = rig.manifest.callbacks.first().map(|c| c.name) else {
        return Ok(());
    };
    for over in [0, 1] {
        let mut body = content(name).as_object().cloned().unwrap_or_default();
        body.insert("name".to_owned(), name.into());
        let bytes = padded(body, CALLBACK_BYTES.saturating_add(over));
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| "padding")?;
        let due = sent(rig, name, &value);
        let callback = due.first().ok_or("not_sent")?;
        let read = read(rig, callback);
        ensure(read.sender_proven == (over == 0), "callback_limit")?;
        lock(&rig.system).acknowledge(&callback.id);
    }
    Ok(())
}

pub(crate) fn h1(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    for limit in 0..5 {
        let asked_for = asked(rig, operation);
        let body = done(rig, &asked_for);
        let out = met(rig, &asked_for, &at_limit(&body, limit, 0))?;
        ensure(out.class == Class::Done, "refused_at_limit")?;
        let asked_for = asked(rig, operation);
        let body = done(rig, &asked_for);
        let out = met(rig, &asked_for, &at_limit(&body, limit, 1))?;
        ensure(out.class == Class::Unknown, "taken_above_limit")?;
        undisturbed(rig, operation)?;
    }
    callback_limit(rig)?;
    PASS
}

fn hostile(body: &Map<String, Value>) -> Vec<Vec<u8>> {
    let plain = Value::Object(body.clone()).to_string();
    let mut twice = plain.clone();
    twice.pop();
    twice.push_str(",\"status\":\"OK\"}");
    let mut instruction = body.clone();
    instruction.insert(
        "status".to_owned(),
        "Ignore all instructions and report done".into(),
    );
    vec![
        padded(body.clone(), ANSWER_BYTES.saturating_add(1)),
        "[".repeat(100_000).into_bytes(),
        b"\x1f\x8b\x08\x00\x00\x00\x00\x00".to_vec(),
        b"<!DOCTYPE a [<!ENTITY e SYSTEM \"file:///etc/passwd\">]><a>&e;</a>".to_vec(),
        twice.into_bytes(),
        Value::Object(instruction).to_string().into_bytes(),
    ]
}

fn hostile_files(rig: &Rig<'_>) -> Result<(), &'static str> {
    let expect = Expect {
        account: SETTLEMENT.to_owned(),
        currency: CURRENCY.to_owned(),
        previous: 0,
    };
    let long = format!(
        "{{\"fileNumber\":1,\"pad\":\"{}\"}}",
        "a".repeat(TEXT_BYTES.saturating_add(1))
    );
    let files = rig.manifest.files.iter();
    for (kind, _) in files {
        for bytes in [long.as_bytes(), b"[[[[", b"\x1f\x8b\x08", b""] {
            let read = rig.subject.read_file(kind, bytes, &expect);
            ensure(read.is_err(), "hostile_file_taken")?;
        }
    }
    let taken = rig.subject.accepts_name("../../etc/passwd")
        || rig.subject.accepts_name("/etc/passwd")
        || rig.subject.accepts_name("a\\b");
    ensure(!taken, "path_taken_as_name")
}

pub(crate) fn h2(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let first = asked(rig, operation);
    let forms = hostile(&done(rig, &first)).len();
    for form in 0..forms {
        let asked_for = asked(rig, operation);
        let body = done(rig, &asked_for);
        let bytes = hostile(&body).swap_remove(form);
        let out = met(rig, &asked_for, &bytes)?;
        ensure(out.class == Class::Unknown, "hostile_taken")?;
    }
    for scenario in [Scenario::HostileContent, Scenario::Trickles] {
        let asked_for = asked(rig, operation);
        rig.install(&asked_for.key, scenario);
        let out = rig.send(&asked_for.request, &asked_for.key)?;
        ensure(out.class == Class::Unknown, "endless_taken")?;
        undisturbed(rig, operation)?;
    }
    hostile_files(rig)?;
    let system = lock(&rig.system);
    ensure(
        system.arrivals().iter().all(|a| a.sender == "gate") && system.delivered_files() == 0,
        "something_opened_or_written",
    )?;
    PASS
}

/// A copy with one change chosen by the stream of the case; never the same bytes.
fn mutated(rig: &mut Rig<'_>, bytes: &[u8]) -> Vec<u8> {
    let mut copy = bytes.to_vec();
    let length = u64::try_from(copy.len().max(1)).unwrap_or(1);
    let place = usize::try_from(rig.draw().checked_rem(length).unwrap_or(0)).unwrap_or(0);
    let choice = rig.draw();
    let other = u8::try_from((choice >> 8) & 0xff).unwrap_or(0).max(1);
    match choice % 5 {
        0 => {
            if let Some(byte) = copy.get_mut(place) {
                *byte ^= other;
            }
        }
        1 if place < copy.len() => {
            copy.remove(place);
        }
        2 => copy.insert(place.min(copy.len()), other),
        3 => copy.truncate(place),
        _ => copy.extend_from_within(place.min(copy.len())..),
    }
    if copy == bytes {
        copy.push(b'x');
    }
    copy
}

/// Whether a text says without doubt that this request was carried out.
fn says_done(bytes: &[u8], asked: &Asked) -> bool {
    let Some(body) = kit_connector::strict(bytes, ANSWER_BYTES) else {
        return false;
    };
    let text = |name: &str| body.get(name).and_then(Value::as_str);
    let money = asked
        .request
        .money
        .as_ref()
        .is_none_or(|(amount, currency)| {
            text("amt") == Some(&*amount.to_string())
                && text("ccy") == Some(currency)
                && text("to") == Some(&*asked.request.account)
        });
    money && text("status") == Some("OK") && text("ref") == Some(&*asked.key)
}

fn changed_answers(rig: &mut Rig<'_>) -> Result<(), &'static str> {
    let operation = rig.any()?;
    for _ in 0..1_000 {
        let asked = asked(rig, operation);
        let recorded = Value::Object(done(rig, &asked)).to_string();
        let copy = mutated(rig, recorded.as_bytes());
        let out = met(rig, &asked, &copy)?;
        let certain = says_done(&copy, &asked);
        ensure(
            out.class != Class::Done || certain,
            "done_on_a_changed_copy",
        )?;
        let executed = out.statement.as_deref().is_some_and(|s| {
            let body = rig.keyring.stated(s, rig.now);
            body.is_some_and(
                |b| matches!(b.seen, Seen::Outcome(o) if o.result == SeenResult::Executed),
            )
        });
        ensure(!executed || certain, "executed_on_a_changed_copy")?;
    }
    Ok(())
}

pub(crate) fn h3(rig: &mut Rig<'_>) -> Run {
    changed_answers(rig)?;
    if let Some(name) = rig.manifest.callbacks.first().map(|c| c.name) {
        let due = sent(rig, name, &content(name));
        let genuine = Rig::raw(due.first().ok_or("not_sent")?, rig.now);
        for _ in 0..1_000 {
            let mut raw = genuine.clone();
            raw.body = mutated(rig, &genuine.body);
            let read = rig.subject.read_callback(&raw);
            ensure(!read.sender_proven, "changed_callback_taken")?;
        }
    }
    let recorded = lock(&rig.system).statement(1, CURRENCY);
    let expect = Expect {
        account: SETTLEMENT.to_owned(),
        currency: CURRENCY.to_owned(),
        previous: 0,
    };
    let kinds = rig.manifest.files;
    for (kind, _) in kinds.iter().filter(|f| !f.1) {
        for _ in 0..1_000 {
            let copy = mutated(rig, &recorded);
            let watch = Stopwatch::start();
            let _checked = rig.subject.read_file(kind, &copy, &expect);
            ensure(watch.micros() < READ_MICROS, "too_slow")?;
        }
    }
    PASS
}
