// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The behaviour of failures, outcomes and the generated codes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fmt;
use std::time::Duration;

use kit_errors::codes::{general::General, movement::Movement};
use kit_errors::{Code, Currency, Failure, ModuleError, Outcome, Outward, Retry, Value};

const SECRET: &str = "cause-only-text";

#[derive(Debug)]
enum Sample {
    Expired,
}

impl fmt::Display for Sample {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(SECRET)
    }
}

impl std::error::Error for Sample {}

impl ModuleError for Sample {
    type Code = Movement;

    fn code(&self) -> Movement {
        match self {
            Self::Expired => Movement::QUOTE_EXPIRED,
        }
    }
}

// Verifies: ARC-060.
#[test]
fn a_variant_has_the_registered_code() {
    let failure = Failure::from(Sample::Expired);
    let code = failure.code();
    assert_eq!(code.to_string(), "WLT-1102");
    assert_eq!(failure.reason(), "QUOTE_EXPIRED");
    assert_eq!(code.message_key(), "error.WLT-1102");
    assert_eq!(failure.retry(), Retry::No);
    let general = Code::from(General::INTERNAL);
    assert_eq!(general.to_string(), "WLT-0001");
}

// Verifies: ARC-060.
#[test]
fn codes_of_a_module_are_distinct() {
    let numbers: BTreeSet<u16> = Movement::ALL
        .iter()
        .map(|c| Code::from(*c).number())
        .collect();
    assert_eq!(numbers.len(), Movement::ALL.len());
}

// Verifies: ARC-064.
#[test]
fn the_cause_reaches_the_log_and_nothing_else() {
    for failure in [
        Failure::from(Sample::Expired),
        Failure::internal(Sample::Expired),
    ] {
        assert_eq!(failure.log_cause().unwrap().to_string(), SECRET);
        assert!(std::error::Error::source(&failure).is_none());
        let outward = Outward::new(&failure, "t-1");
        for text in [
            failure.to_string(),
            format!("{failure:?}"),
            format!("{outward:?}"),
        ] {
            assert!(!text.contains(SECRET), "{text}");
        }
    }
}

// Verifies: ARC-060.
#[test]
fn the_outward_form_carries_values_and_advice() {
    let limit = Value::Money {
        minor: 500,
        currency: Currency::new(*b"XTS").unwrap(),
    };
    let failure = Failure::new(General::TOO_MANY_REQUESTS)
        .with_retry(Retry::After(Duration::from_secs(60)))
        .with_value("remaining", Value::Count(1))
        .with_value("remaining", limit)
        .with_next_step("security/limits");
    let outward = Outward::new(&failure, "t-2");
    assert_eq!(outward.code, "WLT-0009");
    assert_eq!(outward.message_args, vec![("remaining", limit)]);
    assert_eq!(outward.retry, Retry::After(Duration::from_secs(60)));
    assert_eq!(outward.next_step, Some("security/limits"));
    assert_eq!(outward.trace_id, "t-2");
}

// Verifies: ARC-060.
#[test]
fn a_currency_is_three_capital_letters() {
    assert!(Currency::new(*b"xts").is_none());
    assert!(Currency::new(*b"X1S").is_none());
    assert_eq!(Currency::new(*b"XTS").unwrap().letters(), *b"XTS");
}

// Verifies: ARC-060.
#[test]
fn an_unknown_outcome_never_advises_a_repeat() {
    let failure = Failure::new(General::DEADLINE_EXCEEDED).with_retry(Retry::NewIntention);
    let outcome: Outcome<u8> = Outcome::unknown(failure);
    match outcome.map(u16::from) {
        Outcome::Unknown(unresolved) => assert_eq!(unresolved.failure().retry(), Retry::No),
        other => panic!("{other:?}"),
    }
}
