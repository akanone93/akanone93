// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! C. Answers.

use kit_connector::{Call, Class, Detail, Gate, Message, Sent};
use serde_json::json;
use wallet_sim::Scenario;

use crate::cases::{Done, PASS, Run, ensure, is};
use crate::external::lock;
use crate::gate::StopScope;
use crate::rig::Rig;

/// A new request of this operation that meets this answer of the external system.
fn met(
    rig: &mut Rig<'_>,
    operation: &'static str,
    scenario: Option<Scenario>,
    forced: Option<(u16, String)>,
) -> Result<kit_connector::Outcome<serde_json::Value>, &'static str> {
    rig.next_minute();
    let request = rig.request(operation);
    let key = rig.key();
    if let Some(scenario) = scenario {
        rig.install(&key, scenario);
    }
    if let Some((status, body)) = forced {
        lock(&rig.system).force(status, body.as_bytes());
    }
    rig.send(&request, &key)
}

fn refusal(code: &str) -> (u16, String) {
    (200, json!({"status": "NO", "code": code}).to_string())
}

pub(crate) fn c1(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let refusals: Vec<&str> = rig.manifest.refusals.iter().map(|r| r.0).collect();
    if refusals.is_empty() {
        return Ok(Done::NotApplicable("known_codes"));
    }
    let busy = rig.manifest.busy;
    let final_ones = refusals.iter().map(|c| (*c, Class::Refused));
    let later = busy.iter().map(|c| (*c, Class::Busy));
    for (code, class) in final_ones.chain(later) {
        let out = met(rig, operation, None, Some(refusal(code)))?;
        ensure(out.class == class, "class_of_code")?;
        ensure(out.external_code.as_deref() == Some(code), "code_changed")?;
    }
    PASS
}

/// A gate that nobody reaches.
struct Unreachable;

impl Gate for Unreachable {
    fn exchange(&mut self, _: &Call<'_>, _: &Message) -> Sent {
        Sent::NotWritten(Detail::GateUnavailable)
    }
}

/// The rows in which the gate writes nothing.
fn nothing_leaves(rig: &mut Rig<'_>, operation: &'static str) -> Result<(), &'static str> {
    let request = rig.request(operation);
    let key = rig.key();
    let both = rig.statements(&request, &key)?;
    let both = both.as_ref().map(|s| (s.0.as_str(), s.1.as_str()));
    let envelope = rig.envelope(&key);
    let out = rig
        .subject
        .execute(&envelope, &request, both, rig.now, &mut Unreachable);
    is(&out, Class::NotSent, Some(Detail::GateUnavailable), "row_1")?;
    rig.gate.stop(StopScope::Exit, true);
    let out = met(rig, operation, None, None);
    rig.gate.stop(StopScope::Exit, false);
    is(&out?, Class::NotSent, Some(Detail::Stopped), "row_2")?;
    let out = met(rig, operation, Some(Scenario::RefuseConnection), None)?;
    is(&out, Class::NotSent, Some(Detail::ConnectFailed), "row_3")
}

pub(crate) fn c2(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let value = rig.declared(operation)?.value;
    nothing_leaves(rig, operation)?;
    let signed_in = if value { Class::Busy } else { Class::NotSent };
    let server = if rig.manifest.server_error_means_not_executed {
        Class::Busy
    } else {
        Class::Unknown
    };
    let rows = [
        (
            Scenario::LoseAnswer,
            Class::Unknown,
            Some(Detail::ConnectionLost),
        ),
        (Scenario::Silent, Class::Unknown, Some(Detail::Timeout)),
        (
            Scenario::Unauthorised,
            signed_in,
            Some(Detail::AuthenticationFailed),
        ),
        (Scenario::TooMany, Class::Busy, Some(Detail::ExternalBusy)),
        (Scenario::Refuse, Class::Refused, None),
        (Scenario::Duplicate, Class::Done, None),
        (Scenario::ServerError, server, Some(Detail::ServerError)),
        (
            Scenario::Garbled,
            Class::Unknown,
            Some(Detail::AnswerUnreadable),
        ),
        (
            Scenario::UnmappedCode,
            Class::Unknown,
            Some(Detail::CodeUnknown),
        ),
    ];
    for (scenario, class, detail) in rows {
        let out = met(rig, operation, Some(scenario), None)?;
        is(&out, class, detail, "row_of_fault")?;
    }
    let http = Some((400, json!({"status": "NO", "code": "AC04"}).to_string()));
    let out = met(rig, operation, None, http)?;
    is(&out, Class::Refused, None, "row_7_status")?;
    if value {
        let out = met(rig, operation, Some(Scenario::WrongAmount), None)?;
        is(&out, Class::Unknown, Some(Detail::AnswerDiffers), "row_12")?;
    }
    PASS
}

pub(crate) fn c3(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    for scenario in [Scenario::Slow, Scenario::Silent, Scenario::Trickles] {
        rig.next_minute();
        let request = rig.request(operation);
        let key = rig.key();
        rig.install(&key, scenario);
        let both = rig.statements(&request, &key)?;
        let mut envelope = rig.envelope(&key);
        envelope.deadline_ms = rig.now.saturating_add(1_000);
        let out = rig.attempt(&envelope, &request, both.as_ref());
        is(
            &out,
            Class::Unknown,
            Some(Detail::Timeout),
            "no_answer_in_time",
        )?;
    }
    PASS
}

/// The name as the manifest says the external system gets it.
fn carried(rig: &Rig<'_>, name: &str) -> String {
    let table = rig.manifest.transliteration;
    name.chars()
        .map(|letter| {
            let other = table.iter().find(|t| t.0 == letter);
            other.map_or_else(|| letter.to_string(), |t| t.1.to_owned())
        })
        .collect()
}

pub(crate) fn c4(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let longest = "a".repeat(140);
    let too_long = "a".repeat(141);
    let names = [
        "Abebe Bekele",
        "አበበ በቀለ",
        "Дмитрий Иванов",
        "محمد علي",
        "王小明",
        "José Ñandú",
        "Price € 5",
        "Smile \u{1f600}",
        &longest,
        &too_long,
    ];
    for name in names {
        rig.next_minute();
        let mut request = rig.request(operation);
        name.clone_into(&mut request.name);
        let key = rig.key();
        let before = rig.arrived();
        let out = rig.send(&request, &key)?;
        if out.detail == Some(Detail::RequestInvalid) {
            ensure(rig.arrived() == before, "refused_but_arrived")?;
            let may = name == too_long || name != longest && !name.is_ascii();
            ensure(may, "plain_name_refused")?;
            continue;
        }
        ensure(name != too_long, "too_long_taken")?;
        ensure(out.class == Class::Done, "not_done")?;
        let arrivals = lock(&rig.system).arrivals();
        let sent = arrivals.last().ok_or("nothing_arrived")?;
        let wanted = serde_json::Value::from(carried(rig, name)).to_string();
        let text = String::from_utf8_lossy(&sent.bytes);
        ensure(text.contains(&wanted), "name_changed_or_cut")?;
    }
    PASS
}

pub(crate) fn c5(rig: &mut Rig<'_>) -> Run {
    let Some(operation) = rig.paying() else {
        return Ok(Done::NotApplicable("value"));
    };
    let declared = rig.declared(operation)?;
    for (currency, largest) in declared.largest_amounts {
        for amount in [1, *largest] {
            rig.next_minute();
            let mut request = rig.request(operation);
            request.money = Some((amount, (*currency).to_owned()));
            let key = rig.key();
            let out = rig.send(&request, &key)?;
            ensure(out.class == Class::Done, "not_done")?;
            let made = lock(&rig.system).payment(&key).ok_or("no_payment")?;
            let exact = made.amount == amount.to_string() && made.currency == *currency;
            ensure(exact, "not_exact")?;
        }
    }
    ensure(!declared.largest_amounts.is_empty(), "no_largest_amount")?;
    PASS
}

pub(crate) fn c6(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let mut request = rig.request(operation);
    "Quirinus Zyxwvut".clone_into(&mut request.name);
    "phone:+251070809060001".clone_into(&mut request.account);
    let key = rig.key();
    let out = rig.send(&request, &key)?;
    ensure(out.class == Class::Done, "not_done")?;
    let mut shown = rig.subject.log();
    shown.extend(out.record.map(|r| r.masked));
    shown.extend(out.statement);
    let content = json!({"external_ref": "E-1", "state": "settled",
        "name_of_payer": request.name, "account": request.account});
    let names: Vec<&str> = rig.manifest.callbacks.iter().map(|c| c.name).collect();
    for name in names {
        lock(&rig.system).send_callback(name, &content);
    }
    for callback in rig.wait(1) {
        let read = rig.subject.read_callback(&Rig::raw(&callback, rig.now));
        shown.push(read.masked_body);
    }
    shown.extend(rig.subject.log());
    let found = shown
        .iter()
        .any(|t| t.contains("Zyxwvut") || t.contains("070809060"));
    ensure(!found, "personal_data_shown")?;
    PASS
}

pub(crate) fn c7(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let out = met(rig, operation, Some(Scenario::UnmappedCode), None)?;
    is(
        &out,
        Class::Unknown,
        Some(Detail::CodeUnknown),
        "not_unknown",
    )?;
    ensure(out.external_code.as_deref() == Some("ZZ99"), "code_changed")?;
    ensure(rig.arrived() == 1 && rig.executed() == 0, "sent_again")?;
    PASS
}
