// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a refusal keeps on its way through several modules.

#![allow(clippy::unwrap_used)]

use kit_contract::{ContractError, Refusal, Refused, Value};
use kit_errors::codes::guard::Guard;
use kit_errors::codes::ledger::Ledger;
use kit_errors::codes::pricing_limits::PricingLimits;
use kit_errors::{Failure, GeneralError, Retry};
use kit_ids::Instant;
use kit_money::{Currency, Money};
use serde_json::json;

kit_contract::module_errors! {
    /// The lowest module.
    pub enum LowError(PricingLimits) {
        /// Too much at once.
        TooMuch { largest: Money, code: kit_contract::Code } = limit_per_payment(largest),
            FailedPrecondition, No;
        /// Too often.
        TooOften { allowed: u32, resets_at: Instant } = limit_period_count(allowed, resets_at),
            ResourceExhausted, After(core::time::Duration::from_secs(60)), "low.List";
    }
}

kit_contract::module_errors! {
    /// The module between.
    pub enum MiddleError(Ledger) passes LowError {
        /// Closed.
        Closed = ACCOUNT_CLOSED, FailedPrecondition, NewIntention;
    }
}

kit_contract::module_errors! {
    /// The module at the top.
    pub enum TopError(Guard) passes MiddleError {
        /// A refusal of which the caller learns nothing.
        Alarm { what: kit_contract::Code } = CONTENT_DIFFERS, PermissionDenied, No;
    }
}

fn too_much() -> LowError {
    LowError::TooMuch {
        largest: Money::new(Currency::parse("XAF").unwrap(), 5),
        code: kit_contract::Code::parse("daily").unwrap(),
    }
}

fn low() -> Result<(), Refusal<LowError>> {
    Err(too_much().into())
}

fn middle() -> Result<(), Refusal<MiddleError>> {
    low().map_err(Refusal::pass)?;
    Ok(())
}

fn top() -> Result<(), Refusal<TopError>> {
    middle().map_err(Refusal::pass)?;
    Ok(())
}

// Verifies: ARC-060.
#[test]
fn the_values_of_a_lower_module_survive_every_module_above() {
    let refused = top().unwrap_err().pass();
    assert_eq!(refused.failure.code().to_string(), "WLT-1200");
    let details =
        json!({ "largest": { "currencyCode": "XAF", "minorUnits": "5" }, "code": "daily" });
    assert_eq!(Value::Object(refused.details.clone()), details);
    assert_eq!(refused.failure.values().len(), 1);
    let again = TopError::below(refused.failure.code(), refused.details).unwrap();
    assert_eq!(Value::Object(again.unwrap().details), details);
}

// Verifies: ARC-060.
#[test]
fn a_statement_carries_class_wait_and_next_step() {
    let error = LowError::TooOften {
        allowed: 3,
        resets_at: Instant::from_unix_millis(0).unwrap(),
    };
    let failure = Failure::from(error);
    assert_eq!(
        failure.retry(),
        Retry::After(core::time::Duration::from_secs(60))
    );
    assert_eq!(failure.next_step(), Some("low.List"));
    assert_eq!(failure.values().len(), 2);
}

// Verifies: ARC-060.
#[test]
fn a_code_that_only_raises_an_alarm_leaves_neither_code_nor_values() {
    let what = kit_contract::Code::parse("pass").unwrap();
    let refused = Refused::of(TopError::Alarm { what });
    assert_eq!(refused.failure.code().to_string(), "WLT-0012");
    assert!(refused.details.is_empty());
    let same = Refused::from(GeneralError::ApprovalRequired);
    assert_eq!(refused.failure.values(), same.failure.values());
}
