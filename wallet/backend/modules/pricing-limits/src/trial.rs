// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The trial run of a draft (PRL-050): what it would have changed for past movements.

use kit_money::Money;

use crate::error::PricingError;

/// The days of history that a trial needs before it may leave out the reference data.
pub const TRIAL_DAYS: u32 = 30;

/// What one set of rules makes of one movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Priced {
    /// What the institution takes.
    pub income: Money,
    /// What it pays as commission.
    pub commission: Money,
}

/// The result that the approver sees.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Trial {
    /// The movements that were tried.
    pub movements: u64,
    /// Those whose price, commission or acceptance changes.
    pub affected: u64,
    /// The change of income per currency, new less old, over movements that both accept.
    pub income_change: Vec<Money>,
    /// The change of commission per currency, in the same way.
    pub commission_change: Vec<Money>,
    /// Movements that the old rules accept and the new ones refuse.
    pub new_refusals: u64,
    /// Whether the reference data was used, for a history shorter than [`TRIAL_DAYS`].
    pub from_reference: bool,
}

/// The movements that a trial runs over.
#[derive(Debug, Clone, Copy)]
pub struct TrialData<'a, T> {
    /// The movements of the last [`TRIAL_DAYS`] days.
    pub past: &'a [T],
    /// How many of those days the system has a history of.
    pub history_days: u32,
    /// The reference data of the institution.
    pub reference: &'a [T],
}

/// An answer of the rules: a price, or a refusal of this movement. Anything else stops the trial.
fn judged(answer: Result<Priced, PricingError>) -> Result<Option<Priced>, PricingError> {
    match answer {
        Ok(priced) => Ok(Some(priced)),
        Err(PricingError::Refused(_)) => Ok(None),
        Err(other) => Err(other),
    }
}

fn add(sums: &mut Vec<Money>, old: Money, new: Money) -> Result<(), PricingError> {
    let change = new.checked_sub(old)?;
    if change.minor_units() == 0 {
        return Ok(());
    }
    match sums
        .iter_mut()
        .find(|sum| sum.currency() == change.currency())
    {
        Some(sum) => *sum = sum.checked_add(change)?,
        None => sums.push(change),
    }
    Ok(())
}

/// Runs the old and the new rules over the same movements.
///
/// # Errors
/// `Request` if there is nothing to try or a fact is missing; `Money` if a sum is out of range.
/// A trial that fails is no trial.
pub fn trial<T>(
    data: &TrialData<'_, T>,
    old: impl Fn(&T) -> Result<Priced, PricingError>,
    new: impl Fn(&T) -> Result<Priced, PricingError>,
) -> Result<Trial, PricingError> {
    let from_reference = data.history_days < TRIAL_DAYS;
    let movements = if from_reference {
        data.reference
    } else {
        data.past
    };
    if movements.is_empty() {
        return Err(PricingError::Request { field: "movements" });
    }
    let mut result = Trial {
        from_reference,
        ..Trial::default()
    };
    for movement in movements {
        let (before, after) = (judged(old(movement))?, judged(new(movement))?);
        result.movements = result.movements.saturating_add(1);
        if before != after {
            result.affected = result.affected.saturating_add(1);
        }
        match (before, after) {
            (Some(before), Some(after)) => {
                add(&mut result.income_change, before.income, after.income)?;
                let commission = &mut result.commission_change;
                add(commission, before.commission, after.commission)?;
            }
            (Some(_), None) => result.new_refusals = result.new_refusals.saturating_add(1),
            (None, _) => {}
        }
    }
    Ok(result)
}
