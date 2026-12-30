// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The yearly cost (`docs/modules/lending.md` §4.2, LND-009), in whole numbers.

use kit_money::Ppm;

use crate::schedule::{Rhythm, Schedule};
use crate::wide::half_even;

/// The scale of a discount factor.
const SCALE: u128 = 1_000_000_000_000_000_000;
/// A daily factor below every rate that [`Ppm`] can hold.
const LOWEST: u128 = 970_000_000_000_000_000;
const MILLION: u128 = 1_000_000;

/// The method that the country pack names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostMethod {
    /// The effective yearly rate of §4.2.
    Effective,
    /// The periodic rate times the periods of a year.
    Nominal,
}

/// The cost has no yearly rate that can be written: nothing is paid out, or the rate is beyond
/// every number. Such a loan is refused, never shown with another figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoRate;

/// An amount that the borrower pays so many days after the payout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    /// Days after the payout.
    pub days: u32,
    /// Amount in the smallest unit.
    pub amount: i64,
}

fn times(a: u128, b: u128) -> Option<u128> {
    a.checked_mul(b)?.checked_div(SCALE)
}

fn power(mut base: u128, mut exponent: u32) -> Option<u128> {
    let mut result = SCALE;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = times(result, base)?;
        }
        exponent >>= 1;
        if exponent > 0 {
            base = times(base, base)?;
        }
    }
    Some(result)
}

/// The present value of the flows, which stand in the order of their days, for a daily factor.
fn value(flows: &[Flow], daily: u128) -> Option<u128> {
    let (mut sum, mut factor, mut at) = (0_u128, SCALE, 0_u32);
    for flow in flows {
        let step = flow.days.checked_sub(at)?;
        factor = times(factor, power(daily, step)?)?;
        at = flow.days;
        let amount = u128::try_from(flow.amount).ok()?;
        sum = sum.checked_add(amount.checked_mul(factor)?)?;
    }
    Some(sum)
}

/// The largest number between the bounds for which `below` holds, where it holds at `low`.
fn bisect(mut low: u128, mut high: u128, below: impl Fn(u128) -> Option<bool>) -> Option<u128> {
    while high.saturating_sub(low) > 1 {
        let middle = u128::midpoint(low, high);
        if below(middle)? {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(low)
}

/// `1 / (1 + X)` for the effective yearly rate `X` of the flows.
fn yearly_factor(paid_out: u128, flows: &[Flow]) -> Option<u128> {
    let wanted = paid_out.checked_mul(SCALE)?;
    if value(flows, SCALE)? <= wanted {
        return Some(SCALE);
    }
    if value(flows, LOWEST)? >= wanted {
        return None;
    }
    let daily = bisect(LOWEST, SCALE, |daily| Some(value(flows, daily)? < wanted))?;
    power(daily, 365)
}

fn ppm(parts: u128) -> Result<Ppm, NoRate> {
    let parts = i32::try_from(parts).map_err(|_| NoRate)?;
    Ppm::new(parts).map_err(|_| NoRate)
}

/// `(scale / factor − 1) × periods` in parts per million.
fn over_one(factor: u128, periods: u128) -> Option<u128> {
    let dividend = SCALE
        .checked_sub(factor)?
        .checked_mul(MILLION)?
        .checked_mul(periods)?;
    half_even(dividend, factor)
}

fn effective(paid_out: u128, flows: &[Flow]) -> Option<u128> {
    over_one(yearly_factor(paid_out, flows)?, 1)
}

fn nominal(paid_out: u128, flows: &[Flow], rhythm: Rhythm) -> Option<u128> {
    let Some(periods) = rhythm.periods() else {
        let [only] = flows else {
            return None;
        };
        let cost = u128::try_from(only.amount).ok()?.saturating_sub(paid_out);
        let dividend = cost.checked_mul(MILLION)?.checked_mul(365)?;
        return half_even(dividend, paid_out.checked_mul(u128::from(only.days))?);
    };
    let yearly = yearly_factor(paid_out, flows)?;
    let exponent = u32::from(periods);
    // The periodic factor u with u^periods = 1 / (1 + X).
    let periodic = bisect(0, SCALE.checked_add(1)?, |u| {
        Some(power(u, exponent)? <= yearly)
    })?;
    over_one(periodic, u128::from(periods))
}

/// The yearly cost of what is paid out once and paid back by these flows, in the order of
/// their days.
///
/// # Errors
/// [`NoRate`] where there is none that can be written.
pub fn yearly_cost(
    paid_out: i64,
    flows: &[Flow],
    rhythm: Rhythm,
    method: CostMethod,
) -> Result<Ppm, NoRate> {
    let paid_out = u128::try_from(paid_out).ok().filter(|paid| *paid > 0);
    let paid_out = paid_out.ok_or(NoRate)?;
    if flows.iter().any(|flow| flow.days == 0 || flow.amount < 0) {
        return Err(NoRate);
    }
    let parts = match method {
        CostMethod::Effective => effective(paid_out, flows),
        CostMethod::Nominal => nominal(paid_out, flows, rhythm),
    };
    ppm(parts.ok_or(NoRate)?)
}

/// The yearly cost of a schedule: principal, interest and fees of every instalment, counted to
/// its nominal due date. Penalties and optional services are not part of a schedule.
///
/// # Errors
/// [`NoRate`] as [`yearly_cost`].
pub fn of_schedule(
    schedule: &Schedule,
    payout: jiff::civil::Date,
    rhythm: Rhythm,
    method: CostMethod,
) -> Result<Ppm, NoRate> {
    let flows: Result<Vec<Flow>, NoRate> = schedule
        .rows
        .iter()
        .map(|row| {
            let days = crate::schedule::DayCount::Actual365.days(payout, row.due);
            Ok(Flow {
                days: days.map_err(|_| NoRate)?,
                amount: row.total(),
            })
        })
        .collect();
    yearly_cost(schedule.paid_out, &flows?, rhythm, method)
}
