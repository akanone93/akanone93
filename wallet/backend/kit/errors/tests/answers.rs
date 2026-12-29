// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The form on the wire: Rust, TypeScript and Dart read and write the same sample.

#![cfg(feature = "json")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fmt;
use std::time::Duration;

use kit_errors::codes::{
    connectors::Connectors, guard::Guard, identity::Identity, pricing_limits::PricingLimits,
    transfers::Transfers,
};
use kit_errors::{
    Advice, Class, Failure, GeneralError, ModuleError, Names, Outward, Received, ReceivedValue,
    RecordId, Registered, Retry, Statement, ToRead, UnknownCode, Unresolved,
};
use kit_ids::{Instant, MovementId};
use kit_money::{Currency, Money};
use serde_json::Value as Json;

const MOVEMENT: &str = "mov_01kd2ta000ephs4d2pf28aqkff";

/// An error of any module with the advice of the sample.
#[derive(Debug)]
struct Sample(Registered, Retry, Option<&'static str>);

impl fmt::Display for Sample {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("sample")
    }
}

impl std::error::Error for Sample {}

impl ModuleError for Sample {
    type Code = Registered;

    fn statement(&self) -> Statement<Registered> {
        Statement {
            code: self.0,
            class: Class::FailedPrecondition,
            retry: self.1,
            next_step: self.2,
        }
    }
}

fn sample() -> Json {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../errors/sample/errors.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn entries(sample: &Json, list: &str) -> Vec<(String, Json, Json)> {
    let entries = sample.get(list).unwrap().as_array().unwrap();
    assert_ne!(entries.len(), 0);
    let read = |entry: &Json| {
        let answer = entry.get("answer").unwrap().clone();
        let written = entry.get("written").unwrap_or(&answer).clone();
        let name = entry.get("name").unwrap().as_str().unwrap().to_owned();
        (name, answer, written)
    };
    entries.iter().map(read).collect()
}

fn yen(minor_units: i64) -> Money {
    Money::new(Currency::parse("JPY").unwrap(), minor_units)
}

/// What a program answers for the case with this name.
fn answered(name: &str) -> Option<Outward> {
    let refusal = |code: Registered, retry, step| {
        Outward::refusal(&Failure::from(Sample(code, retry, step)), "t-1")
    };
    let unknown = |code| {
        let movement = MovementId::parse(MOVEMENT).unwrap();
        Outward::unresolved(&Unresolved::new(code, movement), "t-1")
    };
    let no = Retry::No;
    Some(match name {
        "amount and instant" => {
            let left = Money::new(Currency::parse("KWD").unwrap(), 50_000);
            let resets_at = Instant::parse("2026-12-24T00:00:00.000Z").unwrap();
            let code = PricingLimits::limit_period_amount(left, resets_at).into();
            refusal(code, Retry::NewIntention, Some("security/limits"))
        }
        "largest amount" => {
            let code = PricingLimits::limit_per_payment(yen(i64::MAX));
            refusal(code.into(), no, None)
        }
        "smallest amount" => {
            let code = PricingLimits::limit_per_payment(yen(i64::MIN));
            refusal(code.into(), no, None)
        }
        "count" => refusal(Identity::pin_wrong(2).into(), no, None),
        "field" => {
            let error = GeneralError::InvalidRequest { field: "amount" };
            Outward::refusal(&error.into(), "t-1")
        }
        "names" => {
            let missing = Names::of(["purpose_code", "payee.town"]).unwrap();
            let code = Transfers::sender_receiver_data_missing(missing);
            refusal(code.into(), no, None)
        }
        "after a time" => {
            let after = Duration::from_millis(89_001);
            Outward::refusal(&GeneralError::TooManyRequests { after }.into(), "t-1")
        }
        "refused proof" => refusal(Guard::CONTENT_DIFFERS.into(), no, Some("guard")),
        "unknown outcome" => unknown(Connectors::OUTCOME_UNKNOWN),
        "unknown after the deadline" => unknown(UnknownCode::DEADLINE_EXCEEDED),
        "unknown outcome of a record" => {
            let record = RecordId::parse("crd_01kd2ta000ephs4d2pf28aqkff").unwrap();
            let unresolved = Unresolved::new(Connectors::OUTCOME_UNKNOWN, record);
            Outward::unresolved(&unresolved, "t-1")
        }
        "code and field of a later release" => return None,
        other => panic!("no case for {other}"),
    })
}

// Verifies: ARC-060, ARC-063, ARC-064.
#[test]
fn every_answer_is_written_as_in_the_sample() {
    for (name, answer, _) in entries(&sample(), "valid") {
        if let Some(outward) = answered(&name) {
            assert_eq!(outward.to_json(), answer, "{name}");
        }
    }
}

fn written(value: &ReceivedValue) -> Json {
    match value {
        ReceivedValue::Count(count) => Json::from(*count),
        ReceivedValue::Text(text) => Json::from(text.as_str()),
        ReceivedValue::Names(names) => names.iter().map(String::as_str).collect(),
        ReceivedValue::Amount {
            currency_code,
            minor_units,
        } => serde_json::json!({
            "currency_code": currency_code,
            "minor_units": minor_units.to_string(),
        }),
    }
}

// Verifies: ARC-060, ARC-063.
#[test]
fn every_valid_answer_is_read() {
    for (name, answer, expected) in entries(&sample(), "valid") {
        let read = Received::read(&answer).unwrap_or_else(|| panic!("not read: {name}"));
        let mut again = serde_json::json!({
            "code": read.code_text,
            "reason": read.reason,
            "message_key": read.message_key,
            "message_args": read
                .message_args
                .iter()
                .map(|(name, value)| (name.clone(), written(value)))
                .collect::<serde_json::Map<_, _>>(),
            "retry": read.advice.name(),
            "trace_id": read.trace_id,
        });
        let fields = again.as_object_mut().unwrap();
        match read.advice {
            Advice::No | Advice::NewIntention => None,
            Advice::After(seconds) => fields.insert("retry_after".into(), seconds.into()),
            Advice::ReadState(ToRead::Movement(id)) => {
                fields.insert("movement_id".into(), id.to_string().into())
            }
            Advice::ReadState(ToRead::Record(id)) => {
                fields.insert("record_id".into(), id.to_string().into())
            }
        };
        if let Some(step) = read.next_step {
            fields.insert("next_step".into(), step.into());
        }
        assert_eq!(again, expected, "{name}");
        let known = read.code.map(|code| code.to_string());
        let registered = !name.contains("later release");
        assert_eq!(known, registered.then_some(read.code_text), "{name}");
    }
}

// Verifies: ARC-060, ARC-063.
#[test]
fn every_malformed_answer_is_refused() {
    for (name, answer, _) in entries(&sample(), "refused") {
        assert_eq!(Received::read(&answer), None, "{name}");
    }
}

// Verifies: ARC-060.
#[test]
fn the_record_of_a_step_is_an_entity_id_of_another_kind() {
    let card = "crd_01kd2ta000ephs4d2pf28aqkff";
    assert_eq!(RecordId::parse(card).unwrap().to_string(), card);
    for text in [
        "",
        "crd",
        "crd_",
        "mov_01kd2ta000ephs4d2pf28aqkff",
        "card_01kd2ta000ephs4d2pf28aqkff",
        "CRD_01kd2ta000ephs4d2pf28aqkff",
        "crd_01KD2TA000EPHS4D2PF28AQKFF",
        "crd_01kd2ta000ephs4d2pf28aqkf",
        "crd_00000000000000000000000000",
        "crd_01kd2ta000ephs4d2pf28aqkff_x",
    ] {
        assert_eq!(RecordId::parse(text), None, "{text}");
    }
}
