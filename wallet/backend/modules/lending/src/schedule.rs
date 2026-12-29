// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The schedule of a loan (`docs/modules/lending.md` §4.1): pure functions over whole numbers
//! of the smallest unit. A calendar date has no time zone, so a change of the local time does
//! not change a number of days.

use jiff::civil::Date;
use jiff::{Span, Unit};
use kit_money::Ppm;

use crate::wide::{half_even, mul_div};

/// The most instalments of a schedule: what one list of an answer holds.
pub const MAX_INSTALMENTS: u16 = 1000;

/// Interest is kept with 12 decimals of the smallest unit.
const FRACTION: u128 = 1_000_000_000_000;
const MILLION: u128 = 1_000_000;
/// The scale of the discount factor of the equal instalment.
const SCALE: u128 = 1_000_000_000_000_000_000_000_000_000_000_000_000;
/// The longest run of days that are no business days.
const LONGEST_REST: u8 = 31;

/// Why no schedule can be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleError {
    /// The amount is not positive, or the fee at payout takes all of it.
    Amount,
    /// No instalment, or more than [`MAX_INSTALMENTS`].
    Term,
    /// A date lies outside the calendar, or the first due date is not after the payout.
    Dates,
    /// A sum does not fit.
    Overflow,
}

/// The time between two due dates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rhythm {
    /// One payment.
    Single,
    /// Every 7 days.
    Weekly,
    /// Every 14 days.
    Biweekly,
    /// The same day of every month, or its last day where it has none.
    Monthly,
}

impl Rhythm {
    /// The periods of a year; none for a single payment.
    #[must_use]
    pub const fn periods(self) -> Option<u16> {
        match self {
            Self::Single => None,
            Self::Weekly => Some(52),
            Self::Biweekly => Some(26),
            Self::Monthly => Some(12),
        }
    }
}

/// How days are counted for interest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayCount {
    /// Calendar days, 365 to the year.
    Actual365,
    /// Every month 30 days, 360 to the year.
    Thirty360,
}

impl DayCount {
    const fn year(self) -> u128 {
        match self {
            Self::Actual365 => 365,
            Self::Thirty360 => 360,
        }
    }

    /// The days of interest from one date to a later one.
    ///
    /// # Errors
    /// [`ScheduleError::Dates`] if the second date is before the first.
    pub fn days(self, from: Date, to: Date) -> Result<u32, ScheduleError> {
        let days = match self {
            Self::Actual365 => {
                let span = from.until((Unit::Day, to));
                i64::from(span.map_err(|_| ScheduleError::Dates)?.get_days())
            }
            Self::Thirty360 => months_of_30(from, to).ok_or(ScheduleError::Dates)?,
        };
        u32::try_from(days).map_err(|_| ScheduleError::Dates)
    }
}

fn months_of_30(from: Date, to: Date) -> Option<i64> {
    let day = |date: Date| {
        let day = if date.day() == date.days_in_month() {
            30
        } else {
            date.day().min(30)
        };
        i64::from(day)
    };
    let years = i64::from(to.year()).checked_sub(i64::from(from.year()))?;
    let months = i64::from(to.month()).checked_sub(i64::from(from.month()))?;
    years
        .checked_mul(360)?
        .checked_add(months.checked_mul(30)?)?
        .checked_add(day(to).checked_sub(day(from))?)
}

/// How the cost of the loan arises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Daily interest on what is still owed.
    Declining(Ppm),
    /// Interest on the whole amount for the whole term, spread equally.
    Flat(Ppm),
    /// A fixed fee or a mark-up in the smallest unit, spread equally; zero for none.
    Charge(i64),
}

/// What a schedule is made of. Amounts are in the smallest unit of one currency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The amount borrowed.
    pub principal: i64,
    /// The number of instalments.
    pub instalments: u16,
    /// The time between them.
    pub rhythm: Rhythm,
    /// The day of the payout.
    pub payout: Date,
    /// The first due date.
    pub first_due: Date,
    /// How the cost arises.
    pub method: Method,
    /// How days are counted.
    pub day_count: DayCount,
    /// Fees taken from the payout.
    pub payout_fee: i64,
    /// Fees of each instalment.
    pub instalment_fee: i64,
}

/// One instalment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// Number from 1.
    pub number: u16,
    /// The nominal date, to which interest runs.
    pub due: Date,
    /// The day by which it is paid: the next business day where the due date is none.
    pub pay: Date,
    /// Principal.
    pub principal: i64,
    /// Interest, or the share of the fee or mark-up of the method.
    pub interest: i64,
    /// Fees of the instalment.
    pub fees: i64,
    /// Principal still owed after it.
    pub outstanding: i64,
}

impl Row {
    /// What is to be paid; a schedule that was made has no sum that does not fit.
    #[must_use]
    pub const fn total(&self) -> i64 {
        self.principal
            .saturating_add(self.interest)
            .saturating_add(self.fees)
    }
}

/// A schedule. Its sums add up exactly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    /// The instalments in their order.
    pub rows: Vec<Row>,
    /// The amount less the fees taken from it.
    pub paid_out: i64,
    /// The sum of all instalments.
    pub total_repaid: i64,
    /// The sum of the interest of all instalments.
    pub interest: i64,
    /// Everything the borrower pays above what is paid out.
    pub total_cost: i64,
}

/// The interest of one day with 12 decimals of the smallest unit (LND-051). The base is the
/// principal that is owed, never interest or penalties (LND-052).
///
/// # Errors
/// [`ScheduleError::Amount`] for a negative principal, [`ScheduleError::Overflow`] if the sum
/// does not fit.
pub fn daily_interest(
    principal: i64,
    yearly_rate: Ppm,
    day_count: DayCount,
) -> Result<u128, ScheduleError> {
    let principal = u128::try_from(principal).map_err(|_| ScheduleError::Amount)?;
    let rate = u128::try_from(yearly_rate.parts()).map_err(|_| ScheduleError::Amount)?;
    let dividend = principal
        .checked_mul(rate)
        .and_then(|product| product.checked_mul(FRACTION / MILLION));
    let dividend = dividend.ok_or(ScheduleError::Overflow)?;
    half_even(dividend, day_count.year()).ok_or(ScheduleError::Overflow)
}

/// What is posted now, in whole smallest units, so that the posted total equals the rounded
/// accrued total (LND-051).
///
/// # Errors
/// [`ScheduleError::Overflow`] if the accrued total does not fit or is below what is posted.
pub fn to_post(accrued_total: u128, posted: i64) -> Result<i64, ScheduleError> {
    let rounded = half_even(accrued_total, FRACTION).ok_or(ScheduleError::Overflow)?;
    let rounded = i64::try_from(rounded).map_err(|_| ScheduleError::Overflow)?;
    let now = rounded.checked_sub(posted).filter(|now| *now >= 0);
    now.ok_or(ScheduleError::Overflow)
}

/// The nominal due date of instalment `number`, counted from 1.
fn due_date(plan: &Plan, number: u16) -> Result<Date, ScheduleError> {
    let after = i64::from(number.saturating_sub(1));
    let span = match plan.rhythm {
        Rhythm::Single => Span::new(),
        Rhythm::Weekly => Span::new().days(after.saturating_mul(7)),
        Rhythm::Biweekly => Span::new().days(after.saturating_mul(14)),
        Rhythm::Monthly => Span::new().months(after),
    };
    plan.first_due
        .checked_add(span)
        .map_err(|_| ScheduleError::Dates)
}

fn pay_date(due: Date, business: impl Fn(Date) -> bool) -> Result<Date, ScheduleError> {
    let mut date = due;
    for _ in 0..=LONGEST_REST {
        if business(date) {
            return Ok(date);
        }
        date = date.tomorrow().map_err(|_| ScheduleError::Dates)?;
    }
    Err(ScheduleError::Dates)
}

/// Equal shares of a total; the last takes the difference and is never negative.
fn share(total: i64, parts: u16) -> Result<i64, ScheduleError> {
    let parts = u128::from(parts);
    let total = u128::try_from(total).map_err(|_| ScheduleError::Amount)?;
    let mut each = half_even(total, parts).ok_or(ScheduleError::Term)?;
    let others = parts.saturating_sub(1);
    if each.checked_mul(others).is_none_or(|sum| sum > total) {
        each = total.checked_div(parts).ok_or(ScheduleError::Term)?;
    }
    i64::try_from(each).map_err(|_| ScheduleError::Overflow)
}

/// `P × i / (1 − (1 + i)^−n)` with `i = rate / periods`, rounded half to even.
fn equal_instalment(
    principal: i64,
    rate: Ppm,
    periods: u16,
    count: u16,
) -> Result<i64, ScheduleError> {
    let none = ScheduleError::Overflow;
    let principal = u128::try_from(principal).map_err(|_| ScheduleError::Amount)?;
    let rate = u128::try_from(rate.parts()).map_err(|_| ScheduleError::Amount)?;
    let whole = MILLION.checked_mul(u128::from(periods)).ok_or(none)?;
    let grown = whole.checked_add(rate).ok_or(none)?;
    let mut discount = SCALE;
    for _ in 0..count {
        discount = mul_div(discount, whole, grown).ok_or(none)?.0;
    }
    let rest = SCALE.checked_sub(discount).ok_or(none)?;
    let weighted = principal.checked_mul(rate).ok_or(none)?;
    let (quotient, below) = mul_div(weighted, SCALE, rest).ok_or(none)?;
    let mut amount = quotient.checked_div(whole).ok_or(none)?;
    let remainder = quotient.checked_rem(whole).ok_or(none)?;
    let half = whole / 2;
    let tie_goes_up = below > 0 || amount & 1 == 1;
    if remainder > half || (remainder == half && tie_goes_up) {
        amount = amount.checked_add(1).ok_or(none)?;
    }
    i64::try_from(amount).map_err(|_| none)
}

/// What every instalment of a plan has in common.
struct Parts {
    /// The equal instalment of a declining loan with a rate.
    instalment: Option<i64>,
    principal: i64,
    interest: i64,
    spread: i64,
}

fn parts(plan: &Plan) -> Result<Parts, ScheduleError> {
    let count = plan.instalments;
    let mut all = Parts {
        instalment: None,
        principal: share(plan.principal, count)?,
        interest: 0,
        spread: 0,
    };
    match plan.method {
        Method::Declining(rate) if rate != Ppm::ZERO && count > 1 => {
            let periods = plan.rhythm.periods().ok_or(ScheduleError::Term)?;
            all.instalment = Some(equal_instalment(plan.principal, rate, periods, count)?);
        }
        Method::Declining(_) => {}
        Method::Flat(rate) => {
            all.spread = flat_interest(plan, rate)?;
            all.interest = share(all.spread, count)?;
        }
        Method::Charge(total) => {
            all.spread = total;
            all.interest = share(total, count)?;
        }
    }
    Ok(all)
}

/// `amount × yearly rate × term in years`.
fn flat_interest(plan: &Plan, rate: Ppm) -> Result<i64, ScheduleError> {
    let (length, year) = if let Some(periods) = plan.rhythm.periods() {
        (u128::from(plan.instalments), u128::from(periods))
    } else {
        let days = plan.day_count.days(plan.payout, plan.first_due)?;
        (u128::from(days), plan.day_count.year())
    };
    let principal = u128::try_from(plan.principal).map_err(|_| ScheduleError::Amount)?;
    let rate = u128::try_from(rate.parts()).map_err(|_| ScheduleError::Amount)?;
    let dividend = principal
        .checked_mul(rate)
        .and_then(|sum| sum.checked_mul(length));
    let divisor = MILLION.checked_mul(year);
    let total = dividend.zip(divisor).and_then(|(a, b)| half_even(a, b));
    let total = total.and_then(|total| i64::try_from(total).ok());
    total.ok_or(ScheduleError::Overflow)
}

/// The days of interest of one period.
fn period_days(plan: &Plan, number: u16, from: Date, to: Date) -> Result<u32, ScheduleError> {
    let regular =
        plan.day_count == DayCount::Thirty360 && plan.rhythm == Rhythm::Monthly && number > 1;
    if regular {
        Ok(30)
    } else {
        plan.day_count.days(from, to)
    }
}

fn check(plan: &Plan) -> Result<i64, ScheduleError> {
    let paid_out = plan.principal.checked_sub(plan.payout_fee);
    let fees_fit = plan.payout_fee >= 0 && plan.instalment_fee >= 0;
    let paid_out = paid_out.filter(|paid| *paid > 0 && fees_fit && plan.principal > 0);
    let count = plan.instalments;
    let one = plan.rhythm != Rhythm::Single || count == 1;
    if count == 0 || count > MAX_INSTALMENTS || !one {
        return Err(ScheduleError::Term);
    }
    if plan.first_due <= plan.payout {
        return Err(ScheduleError::Dates);
    }
    paid_out.ok_or(ScheduleError::Amount)
}

/// The schedule of a plan. `business` says which days are business days.
///
/// The principal of an instalment before the last is never below zero nor above what is still
/// owed; the last takes the whole remaining principal, so the principal adds up for every plan.
///
/// # Errors
/// [`ScheduleError`] for a plan that has no schedule.
pub fn schedule(plan: &Plan, business: impl Fn(Date) -> bool) -> Result<Schedule, ScheduleError> {
    schedule_moved(plan, 0, business)
}

fn shifted(date: Date, days: i64) -> Result<Date, ScheduleError> {
    date.checked_add(Span::new().days(days))
        .map_err(|_| ScheduleError::Dates)
}

/// The schedule of a plan whose payout came `moved` days later than planned: the payout and
/// every due date move by the same days and interest is worked out anew (LND-043).
///
/// # Errors
/// [`ScheduleError`] for a plan that has no schedule.
pub fn schedule_moved(
    plan: &Plan,
    moved: i64,
    business: impl Fn(Date) -> bool,
) -> Result<Schedule, ScheduleError> {
    let paid_out = check(plan)?;
    let parts = parts(plan)?;
    let mut rows = Vec::with_capacity(usize::from(plan.instalments));
    let start = shifted(plan.payout, moved)?;
    let (mut owed, mut spread, mut from) = (plan.principal, parts.spread, start);
    let (mut total, mut interest_total) = (0_i64, 0_i64);
    for number in 1..=plan.instalments {
        let due = shifted(due_date(plan, number)?, moved)?;
        let last = number == plan.instalments;
        let interest = match plan.method {
            Method::Declining(rate) => {
                let days = period_days(plan, number, from, due)?;
                let daily = daily_interest(owed, rate, plan.day_count)?;
                let period = daily.checked_mul(u128::from(days));
                to_post(period.ok_or(ScheduleError::Overflow)?, 0)?
            }
            _ if last => spread,
            _ => parts.interest.min(spread),
        };
        let principal = if last {
            owed
        } else {
            let wanted = parts
                .instalment
                .map_or(parts.principal, |amount| amount.saturating_sub(interest));
            wanted.clamp(0, owed)
        };
        owed = owed.saturating_sub(principal);
        spread = spread.saturating_sub(interest).max(0);
        let row = Row {
            number,
            due,
            pay: pay_date(due, &business)?,
            principal,
            interest,
            fees: plan.instalment_fee,
            outstanding: owed,
        };
        let amount = principal
            .checked_add(interest)
            .and_then(|sum| sum.checked_add(row.fees));
        total = amount
            .and_then(|amount| total.checked_add(amount))
            .ok_or(ScheduleError::Overflow)?;
        interest_total = interest_total.saturating_add(interest);
        rows.push(row);
        from = due;
    }
    Ok(Schedule {
        rows,
        paid_out,
        total_repaid: total,
        interest: interest_total,
        total_cost: total.checked_sub(paid_out).ok_or(ScheduleError::Overflow)?,
    })
}
