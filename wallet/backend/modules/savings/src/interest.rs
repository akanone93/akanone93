// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Interest as pure functions over whole numbers (`SAV-020..026`). Accrued interest is counted
//! in units of 10^-12 of the currency unit, money in minor units.

use jiff::civil::Date;

use crate::{DayCount, ProductTerms};

const DECIMALS: u32 = 12;
const WHOLE: i128 = 1_000_000;

/// The result does not fit; nothing may be booked from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overflow;

/// One posting: `gross` is `tax` and `net` together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Posting {
    /// Interest of the period.
    pub gross: i64,
    /// Tax kept back, shown as its own line.
    pub tax: i64,
    /// What the account receives.
    pub net: i64,
}

/// The days of the year of a date by the day count.
#[must_use]
pub fn year_days(day_count: DayCount, date: Date) -> i128 {
    match day_count {
        DayCount::Actual365 => 365,
        DayCount::Actual360 => 360,
        DayCount::ActualActual => {
            if date.in_leap_year() {
                366
            } else {
                365
            }
        }
    }
}

/// How many units of 10^-12 one minor unit of a currency with these decimals is.
fn scale(decimals: u8) -> Option<i128> {
    10_i128.checked_pow(DECIMALS.checked_sub(u32::from(decimals))?)
}

/// The interest of one business date on the closing booked balance, tier by tier, cut off
/// after the twelfth decimal. Nothing for terms that are not valid, for a product of the
/// Islamic type and for a number that does not fit. A balance below zero earns nothing.
#[must_use]
pub fn accrue(balance: i64, decimals: u8, terms: &ProductTerms, date: Date) -> Option<i128> {
    if terms.islamic || !terms.is_valid() {
        return None;
    }
    let mut yearly: i128 = 0;
    for tier in &terms.tiers {
        let top = tier.to.map_or(balance, |to| to.min(balance));
        let part = i128::from(top).checked_sub(i128::from(tier.from))?.max(0);
        yearly = yearly.checked_add(part.checked_mul(i128::from(tier.rate_ppm))?)?;
    }
    let divisor = WHOLE.checked_mul(year_days(terms.day_count, date))?;
    yearly.checked_mul(scale(decimals)?)?.checked_div(divisor)
}

/// A quotient rounded to the nearest whole, a half to the even one; for no negative number.
fn half_even(dividend: i128, divisor: i128) -> Option<i128> {
    let quotient = dividend.checked_div(divisor)?;
    let twice = dividend.checked_rem(divisor)?.checked_mul(2)?;
    let up = twice > divisor || twice == divisor && quotient.checked_rem(2)? != 0;
    quotient.checked_add(i128::from(up))
}

/// What is to be posted: the sum of all days up to the posting date, rounded once, less what
/// earlier postings have booked. So daily accrual, postings and corrections add up exactly.
/// Nothing where the difference is not above zero: it is netted with the next posting.
///
/// # Errors
/// [`Overflow`] where a number does not fit.
pub fn posting(
    total_accrued: i128,
    posted_gross: i64,
    decimals: u8,
    tax_ppm: i32,
) -> Result<Option<Posting>, Overflow> {
    let compute = || {
        let due = half_even(total_accrued.max(0), scale(decimals)?)?;
        let gross = due.checked_sub(i128::from(posted_gross))?;
        if gross <= 0 {
            return Some(None);
        }
        let tax = half_even(gross.checked_mul(i128::from(tax_ppm))?, WHOLE)?;
        let net = gross.checked_sub(tax)?;
        Some(Some(Posting {
            gross: i64::try_from(gross).ok()?,
            tax: i64::try_from(tax).ok()?,
            net: i64::try_from(net).ok()?,
        }))
    };
    compute().ok_or(Overflow)
}

/// Accrued interest as a decimal text of the currency unit with twelve places.
#[must_use]
pub fn decimal_text(accrued: i128) -> String {
    let sign = if accrued < 0 { "-" } else { "" };
    let units = accrued.unsigned_abs();
    let one = 10_u128.pow(DECIMALS);
    let whole = units.checked_div(one).unwrap_or_default();
    let part = units.checked_rem(one).unwrap_or_default();
    format!("{sign}{whole}.{part:012}")
}

fn rate_at(terms: &ProductTerms, balance: i64) -> i32 {
    let holds = |from: i64, to: Option<i64>| from <= balance && to.is_none_or(|to| balance < to);
    let tier = terms.tiers.iter().find(|t| holds(t.from, t.to));
    tier.map_or(0, |t| t.rate_ppm)
}

/// Whether some balance earns less under the new terms.
fn is_lower(new: &ProductTerms, old: &ProductTerms) -> bool {
    let starts = new.tiers.iter().chain(&old.tiers).map(|t| t.from);
    starts
        .into_iter()
        .any(|at| rate_at(new, at) < rate_at(old, at))
}

/// The version of the terms of a product that counts on a date (`SAV-024`): a higher rate
/// counts from its start, a lower one only once the customer was informed at least the notice
/// period before. `informed` holds each version with the date of its `savings.rateChanged`.
#[must_use]
pub fn terms_on<'t>(
    terms: &'t [ProductTerms],
    product: &str,
    date: Date,
    informed: &[(u32, Date)],
    notice_days: u32,
) -> Option<&'t ProductTerms> {
    let mut versions: Vec<&ProductTerms> = terms
        .iter()
        .filter(|t| t.product == product && t.from <= date && t.is_valid())
        .collect();
    versions.sort_by_key(|t| t.version);
    let noticed = |version: u32| {
        informed.iter().any(|(v, on)| {
            let span = jiff::Span::new().try_days(i64::from(notice_days));
            let due = span.ok().and_then(|span| on.checked_add(span).ok());
            *v == version && due.is_some_and(|due| due <= date)
        })
    };
    let mut held: Option<&ProductTerms> = None;
    for next in versions {
        if held.is_none_or(|old| !is_lower(next, old) || noticed(next.version)) {
            held = Some(next);
        }
    }
    held
}
