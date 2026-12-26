// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Interest up to a day and the parts of a repayment (LND-051, LND-063..066): pure functions
//! over whole numbers.

use jiff::civil::Date;
use kit_money::Ppm;

use crate::fault::Fault;
use crate::loan::Loan;
use crate::offer::date;
use crate::schedule::{DayCount, daily_interest, to_post};

/// A part of what is owed, in the order of `lending.allocationOrder`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Costs.
    Costs,
    /// Penalties.
    Penalty,
    /// Interest.
    Interest,
    /// Principal, the oldest instalment first.
    Principal,
}

/// What is owed, in the smallest unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Owed {
    /// Costs.
    pub costs: i64,
    /// Penalties.
    pub penalty: i64,
    /// Interest.
    pub interest: i64,
    /// Principal.
    pub principal: i64,
}

impl Owed {
    /// All parts together; nothing where they do not fit.
    #[must_use]
    pub fn total(&self) -> Option<i64> {
        let sum = self.costs.checked_add(self.penalty)?;
        sum.checked_add(self.interest)?.checked_add(self.principal)
    }
}

/// Divides a payment over what is owed in this order; the second value is what is left over.
/// The parts and the rest add up to the payment.
#[must_use]
pub fn allocate(amount: i64, owed: &Owed, order: &[Part; 4]) -> (Owed, i64) {
    let mut rest = amount.max(0);
    let mut paid = Owed::default();
    for part in order {
        let (due, to) = match part {
            Part::Costs => (owed.costs, &mut paid.costs),
            Part::Penalty => (owed.penalty, &mut paid.penalty),
            Part::Interest => (owed.interest, &mut paid.interest),
            Part::Principal => (owed.principal, &mut paid.principal),
        };
        *to = due.clamp(0, rest);
        rest = rest.saturating_sub(*to);
    }
    (paid, rest)
}

/// One row of accrual to write.
#[derive(Clone, Debug)]
pub(crate) struct Step {
    pub(crate) on: Date,
    pub(crate) fraction: u128,
    pub(crate) posted: i64,
    pub(crate) costs: i64,
    pub(crate) closes: bool,
}

/// How the interest of a loan arises; none for a fee, a mark-up or flat interest, whose share
/// is posted at its due date only.
#[derive(Clone, Copy)]
pub(crate) struct Rate(
    pub(crate) Option<(Ppm, DayCount)>,
    pub(crate) crate::penalty::Penalty,
);

fn interest(rate: (Ppm, DayCount), base: i64, from: Date, to: Date) -> Result<u128, Fault> {
    let days = rate.1.days(from, to).map_err(|_| Fault::Damaged)?;
    let daily = daily_interest(base.max(0), rate.0, rate.1).map_err(|_| Fault::Damaged)?;
    daily.checked_mul(days.into()).ok_or(Fault::Damaged)
}

fn number(text: &str) -> Result<u128, Fault> {
    text.parse().map_err(|_| Fault::Damaged)
}

/// The principal of the instalments for which `falls` holds that is not paid yet.
pub(crate) fn unpaid(loan: &Loan, falls: impl Fn(Date) -> bool) -> Result<i64, Fault> {
    let mut due = 0_i64;
    for line in &loan.schedule {
        if falls(date(&line.pay)?) {
            due = due.saturating_add(line.principal);
        }
    }
    let paid = loan.principal.saturating_sub(loan.outstanding);
    Ok(due.saturating_sub(paid).clamp(0, loan.outstanding))
}

/// The rows that bring a loan from the day up to which interest is counted to `to`. With
/// `whole` the running period is posted up to `to`; otherwise only the interest of late
/// principal, the rest is collected at its due date.
pub(crate) fn accrue(loan: &Loan, rate: Rate, to: Date, whole: bool) -> Result<Vec<Step>, Fault> {
    let mut from = date(loan.accrued_to.as_deref().ok_or(Fault::Damaged)?)?;
    let mut fraction = number(&loan.period_fraction)?;
    let mut posted = loan.period_posted;
    let mut steps = Vec::new();
    // After a death nothing more arises (LND-087).
    if loan.frozen || loan.state == "written_off" {
        return Ok(steps);
    }
    let mut start = date(loan.disbursed_on.as_deref().ok_or(Fault::Damaged)?)?;
    let post = |total: u128, posted: i64| to_post(total, posted).map_err(|_| Fault::Damaged);
    for line in &loan.schedule {
        let due = date(&line.due)?;
        if due <= from {
            start = due;
            continue;
        }
        if due > to {
            break;
        }
        let now = match rate.0 {
            Some(rate) => {
                let grown = interest(rate, loan.outstanding, from, due)?;
                fraction = fraction.checked_add(grown).ok_or(Fault::Damaged)?;
                let now = post(fraction, posted)?;
                // A cut instalment never posts more than it shows (LND-043).
                if line.capped {
                    now.min(line.interest.saturating_sub(posted).max(0))
                } else {
                    now
                }
            }
            None => line.interest.saturating_sub(posted).max(0),
        };
        steps.push(Step {
            on: due,
            fraction,
            posted: now,
            costs: line.fees,
            closes: true,
        });
        (from, start, fraction, posted) = (due, due, 0, 0);
    }
    if let Some(rate) = rate.0.filter(|_| to > from) {
        let grown = interest(rate, loan.outstanding, from, to)?;
        fraction = fraction.checked_add(grown).ok_or(Fault::Damaged)?;
        let now = if whole {
            post(fraction, posted)?
        } else {
            let late = unpaid(loan, |pay| pay < to)?;
            let late = interest(rate, late, start, to)?;
            post(late, 0)?.saturating_sub(posted).max(0)
        };
        steps.push(Step {
            on: to,
            fraction,
            posted: now,
            costs: 0,
            closes: false,
        });
    }
    Ok(steps)
}
