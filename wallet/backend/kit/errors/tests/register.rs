// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The behaviour of failures, outcomes and the generated codes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fmt;
use std::time::Duration;

use kit_errors::codes::{
    self, connectors::Connectors, general::General, guard::Guard, movement::Movement,
};
use kit_errors::{
    Advice, Class, Code, Failure, GeneralError, ModuleError, Outcome, Outward, Registered, Retry,
    Statement, UnknownCode, Unresolved, Value,
};
use kit_ids::{FixedClock, Instant, MovementId, SeededRandom};

const SECRET: &str = "cause-only-text";

#[derive(Debug)]
enum Sample {
    Expired,
    Forged(Guard),
}

impl fmt::Display for Sample {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(SECRET)
    }
}

impl std::error::Error for Sample {}

impl ModuleError for Sample {
    type Code = Registered;

    fn statement(&self) -> Statement<Registered> {
        match self {
            Self::Expired => Statement {
                code: Movement::QUOTE_EXPIRED.into(),
                class: Class::FailedPrecondition,
                retry: Retry::NewIntention,
                next_step: Some("send/quote"),
            },
            Self::Forged(code) => Statement {
                code: (*code).into(),
                class: Class::Unauthenticated,
                retry: Retry::After(Duration::from_secs(5)),
                next_step: Some("guard/evidence"),
            },
        }
    }
}

fn movement() -> MovementId {
    let clock = FixedClock::new(Instant::from_unix_millis(1_766_400_000_000).unwrap());
    MovementId::new(&clock, &SeededRandom::new(7))
}

/// Everything that a program could send or write about a failure, except its records.
fn texts(failure: &Failure) -> [String; 3] {
    let outward = Outward::refusal(failure, "t-1");
    [
        failure.to_string(),
        format!("{failure:?}"),
        format!("{outward:?}"),
    ]
}

// Verifies: ARC-060.
#[test]
fn a_variant_has_what_its_module_states() {
    let failure = Failure::from(Sample::Expired);
    let code = failure.code();
    assert_eq!(code.to_string(), "WLT-1102");
    assert_eq!(failure.reason(), "QUOTE_EXPIRED");
    assert_eq!(code.message_key(), "error.WLT-1102");
    let outward = Outward::refusal(&failure, "t-2");
    assert_eq!(outward.code(), code);
    assert_eq!(outward.class(), Class::FailedPrecondition);
    assert_eq!(outward.advice(), Advice::NewIntention);
    assert_eq!(outward.next_step(), Some("send/quote"));
    assert_eq!(outward.trace_id(), "t-2");
    assert_eq!(General::INTERNAL.code().to_string(), "WLT-0001");
}

// Verifies: ARC-060.
#[test]
fn every_code_is_distinct_and_can_be_found() {
    let all: Vec<Code> = codes::ALL.iter().flat_map(|m| m.iter().copied()).collect();
    let numbers: BTreeSet<u16> = all.iter().map(|code| code.number()).collect();
    assert_eq!(numbers.len(), all.len());
    for code in all {
        assert_eq!(codes::find(code.number()), Some(code));
    }
    assert_eq!(codes::find(9999), None);
}

// Verifies: ARC-064.
#[test]
fn the_cause_reaches_the_log_and_nothing_else() {
    for failure in [
        Failure::from(Sample::Expired),
        Failure::internal(Sample::Expired),
    ] {
        assert_eq!(failure.log_cause().unwrap().to_string(), SECRET);
        assert!(failure.for_watch().is_none());
        assert!(std::error::Error::source(&failure).is_none());
        for text in texts(&failure) {
            assert!(!text.contains(SECRET), "{text}");
        }
    }
}

// Verifies: ARC-064.
#[test]
fn an_alarm_never_leaves_by_name_and_all_look_the_same() {
    let general = Outward::refusal(&GeneralError::ApprovalRequired.into(), "t-1");
    assert_eq!(general.code().to_string(), "WLT-0012");
    let guard = [
        Guard::INSTRUCTION_INVALID,
        Guard::CLASS_NOT_ALLOWED,
        Guard::CONTENT_DIFFERS,
        Guard::ALREADY_USED,
        Guard::NOT_OWNER,
    ];
    for code in guard {
        let failure = Failure::from(Sample::Forged(code));
        assert_eq!(Outward::refusal(&failure, "t-1"), general);
        for text in texts(&failure) {
            let named = text.contains(code.code().reason()) || text.contains("WLT-26");
            assert!(!named && !text.contains(SECRET), "{text}");
        }
        assert!(failure.log_cause().is_none());
        let record = failure.for_watch().unwrap();
        assert_eq!(record.code(), code.code());
        assert_eq!(record.cause().to_string(), SECRET);
    }
    let refused = Failure::proof_refused(Sample::Expired);
    assert_eq!(Outward::refusal(&refused, "t-1"), general);
    assert!(refused.log_cause().is_none());
    assert_eq!(refused.for_watch().unwrap().cause().to_string(), SECRET);
}

// Verifies: ARC-064.
#[test]
fn exactly_the_codes_marked_as_alarm_are_hidden() {
    let all = codes::ALL.iter().flat_map(|module| module.iter());
    let hidden: Vec<u16> = all.filter(|c| c.is_alarm()).map(|c| c.number()).collect();
    assert_eq!(hidden, [1607, 1608, 1620, 2650, 2652, 2654, 2655, 2656]);
}

// Verifies: ARC-063.
#[test]
fn an_unknown_outcome_names_its_movement_and_asks_to_read_it() {
    for (code, text) in [
        (UnknownCode::DEADLINE_EXCEEDED, "WLT-0011"),
        (Connectors::OUTCOME_UNKNOWN, "WLT-1604"),
    ] {
        let unresolved = Unresolved::new(code, movement()).with_cause(Sample::Expired);
        assert_eq!(unresolved.log_cause().unwrap().to_string(), SECRET);
        assert!(!format!("{unresolved:?}").contains(SECRET));
        let outcome: Outcome<u8> = Outcome::Unknown(unresolved);
        let Outcome::Unknown(unresolved) = outcome.map(u16::from) else {
            panic!("an unknown outcome became known");
        };
        let outward = Outward::unresolved(&unresolved, "t-3");
        assert_eq!(outward.code().to_string(), text);
        assert_eq!(outward.advice(), Advice::ReadState(movement()));
        assert_eq!(outward.class(), Class::DeadlineExceeded);
        assert!(!format!("{outward:?}").contains(SECRET));
    }
}

// Verifies: ARC-060.
#[test]
fn a_wait_is_rounded_up_to_whole_seconds() {
    for (after, seconds) in [
        (Duration::ZERO, 0),
        (Duration::from_nanos(1), 1),
        (Duration::from_secs(60), 60),
        (Duration::from_millis(60_001), 61),
        (Duration::MAX, u32::MAX),
    ] {
        let failure = Failure::from(GeneralError::StillRunning { after });
        let outward = Outward::refusal(&failure, "t-4");
        assert_eq!(outward.advice(), Advice::After(seconds));
    }
}

// Verifies: ARC-060.
#[test]
fn every_general_error_has_its_own_code() {
    let after = Duration::from_secs(1);
    let all = [
        GeneralError::InvalidRequest { field: "amount" },
        GeneralError::NotAuthenticated,
        GeneralError::NotFound,
        GeneralError::NotAllowed,
        GeneralError::ChangedMeanwhile,
        GeneralError::KeyReused,
        GeneralError::StillRunning { after },
        GeneralError::TooManyRequests { after },
        GeneralError::DependencyUnavailable { after },
        GeneralError::DeadlineExceeded,
        GeneralError::ApprovalRequired,
        GeneralError::FeatureDisabled,
        GeneralError::Maintenance { after },
        GeneralError::AssuranceTooLow,
        GeneralError::StaffApprovalPending,
        GeneralError::ReducedService,
        GeneralError::StoppedForSafety,
    ];
    let mut numbers: BTreeSet<u16> = all
        .iter()
        .map(|error| Failure::from(*error).code().number())
        .collect();
    numbers.insert(Failure::internal(Sample::Expired).code().number());
    let general: BTreeSet<u16> = General::ALL.iter().map(|code| code.number()).collect();
    assert_eq!(numbers, general);
    let failure = Failure::from(GeneralError::InvalidRequest { field: "amount" });
    assert_eq!(failure.values(), [("field", Value::Field("amount"))]);
}

// Verifies: ARC-060.
#[test]
fn the_classes_are_those_of_the_document() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../docs/contracts/errors.md"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let rows = text.split("## 2. Classes").nth(1).unwrap();
    let rows = rows.split("## 3.").next().unwrap();
    let mut documented = BTreeSet::new();
    for row in rows.lines() {
        let mut cells = row.split('|').skip(1);
        let http = cells.next().and_then(|c| c.trim().parse::<u16>().ok());
        if let Some((http, names)) = http.zip(cells.next()) {
            let names = names.split(',').map(|n| n.trim().trim_matches('`'));
            documented.extend(names.map(|name| (http, name.to_owned())));
        }
    }
    let classes = Class::ALL.iter().filter(|c| **c != Class::Internal);
    let built: BTreeSet<(u16, String)> = classes
        .map(|class| (class.http(), class.connect().to_owned()))
        .collect();
    assert_eq!(built, documented);
}
