// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The trial run of a draft.

#![allow(
    clippy::trivially_copy_pass_by_ref,
    clippy::unnecessary_wraps,
    reason = "helpers have the signature that the trial takes; helpers have the signature of their caller"
)]

use pricing_limits::{Priced, PricingError, PricingRefusal, TRIAL_DAYS, TrialData, trial};

use crate::support::units;

fn priced(fee: i64) -> Result<Priced, PricingError> {
    Ok(Priced {
        income: units("XOF", fee),
        commission: units("XOF", fee / 10),
    })
}

fn old(amount: &i64) -> Result<Priced, PricingError> {
    priced(*amount / 100)
}

fn new(amount: &i64) -> Result<Priced, PricingError> {
    match *amount {
        5000 => Err(PricingRefusal::NoFeeRule.into()),
        2000 => priced(50),
        _ => old(amount),
    }
}

// Verifies: PRL-050.
#[test]
fn a_trial_shows_affected_movements_changes_and_new_refusals() {
    let past = [1000, 2000, 5000];
    let data = |history_days| TrialData {
        past: &past[..],
        history_days,
        reference: &[1000][..],
    };
    let found = trial(&data(TRIAL_DAYS), old, new).unwrap();
    assert_eq!(
        (found.movements, found.affected, found.new_refusals),
        (3, 2, 1)
    );
    assert_eq!(found.income_change, [units("XOF", 30)]);
    assert_eq!(found.commission_change, [units("XOF", 3)]);
    assert!(!found.from_reference);
    let short = trial(&data(TRIAL_DAYS - 1), old, new).unwrap();
    assert_eq!((short.movements, short.from_reference), (1, true));
}

// Verifies: PRL-050.
#[test]
fn a_trial_over_nothing_or_with_a_missing_fact_is_no_trial() {
    let data = TrialData::<i64> {
        past: &[],
        history_days: TRIAL_DAYS,
        reference: &[1],
    };
    assert!(trial(&data, old, new).is_err());
    let one = TrialData {
        past: &[1][..],
        ..data
    };
    let unknown = |_: &i64| Err(PricingError::Request { field: "facts" });
    assert!(trial(&one, old, unknown).is_err());
}
