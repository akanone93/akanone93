// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a recurring payment is (`INS-040`, `INS-041`): at least three payments to one receiver
//! with similar amounts, each one interval after the one before. Days and amounts only.

use jiff::Span;
use jiff::civil::Date;

use crate::Fault;
use crate::calendar::add_months;

/// How often a payment comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Every {
    Week,
    Month,
    Year,
}

impl Every {
    pub(crate) const ALL: [Self; 3] = [Self::Week, Self::Month, Self::Year];

    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
        }
    }

    pub(crate) fn of(code: &str) -> Result<Self, Fault> {
        let found = Self::ALL.into_iter().find(|every| every.code() == code);
        found.ok_or(Fault::Damaged("interval"))
    }

    /// The days that are shown for the interval.
    pub(crate) const fn days(self) -> u32 {
        match self {
            Self::Week => 7,
            Self::Month => 30,
            Self::Year => 365,
        }
    }

    /// The day `steps` intervals after `day`.
    pub(crate) fn after(self, day: Date, steps: u32) -> Result<Date, Fault> {
        let steps = i32::try_from(steps).map_err(|_| Fault::Damaged("steps"))?;
        match self {
            Self::Week => add_days(day, i64::from(steps).saturating_mul(7)),
            Self::Month => add_months(day, steps),
            Self::Year => add_months(day, steps.saturating_mul(12)),
        }
    }
}

pub(crate) fn add_days(day: Date, days: i64) -> Result<Date, Fault> {
    let span = Span::new().try_days(days);
    let moved = span.and_then(|span| day.checked_add(span));
    moved.map_err(|_| Fault::Damaged("day"))
}

/// The days from `from` to `to`, negative where `to` is earlier.
pub(crate) fn days_between(from: Date, to: Date) -> Result<i64, Fault> {
    let span = from.until(to).map_err(|_| Fault::Damaged("day"))?;
    Ok(i64::from(span.get_days()))
}

pub(crate) fn near(a: Date, b: Date, tolerance: u32) -> Result<bool, Fault> {
    Ok(days_between(a, b)?.unsigned_abs() <= u64::from(tolerance))
}

/// Whether an amount differs from another by at most `percent` of it.
pub(crate) fn similar(amount: i64, usual: i64, percent: u32) -> bool {
    let difference = i128::from(amount)
        .saturating_sub(i128::from(usual))
        .saturating_abs();
    difference.saturating_mul(100) <= i128::from(usual).saturating_mul(i128::from(percent))
}

/// Whether an amount is above the usual one by more than `percent` of it.
pub(crate) fn rose(amount: i64, usual: i64, percent: u32) -> bool {
    let above = i128::from(amount).saturating_sub(i128::from(usual));
    above.saturating_mul(100) > i128::from(usual).saturating_mul(i128::from(percent))
}

/// One payment to a receiver.
#[derive(Clone, Debug)]
pub(crate) struct Paid {
    pub(crate) day: Date,
    pub(crate) amount: i64,
    pub(crate) account: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) every: Every,
    pub(crate) usual: i64,
    pub(crate) last: Date,
    pub(crate) next: Date,
    pub(crate) account: Option<String>,
}

/// The tolerances of §9.
#[derive(Clone, Copy)]
pub(crate) struct Tolerance {
    pub(crate) days: u32,
    pub(crate) percent: u32,
}

/// The interval between the last three of these payments, newest first.
fn interval(same: &[&Paid], tolerance: Tolerance) -> Result<Option<Found>, Fault> {
    let [last, middle, first, ..] = same else {
        return Ok(None);
    };
    for every in Every::ALL {
        if near(every.after(first.day, 1)?, middle.day, tolerance.days)?
            && near(every.after(middle.day, 1)?, last.day, tolerance.days)?
        {
            let mut amounts = [last.amount, middle.amount, first.amount];
            amounts.sort_unstable();
            let [_, usual, _] = amounts;
            return Ok(Some(Found {
                every,
                usual,
                last: last.day,
                next: every.after(last.day, 1)?,
                account: last.account.clone(),
            }));
        }
    }
    Ok(None)
}

/// The recurring payment in the payments to one receiver in one currency, newest first. Other
/// purchases there do not hide it: the amounts of one of the latest five are followed.
pub(crate) fn detect(paid: &[Paid], tolerance: Tolerance) -> Result<Option<Found>, Fault> {
    for (at, reference) in paid.iter().enumerate().take(5) {
        let same: Vec<&Paid> = paid
            .iter()
            .skip(at)
            .filter(|p| similar(p.amount, reference.amount, tolerance.percent))
            .collect();
        if let Some(found) = interval(&same, tolerance)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

    use jiff::civil::{Date, date};

    use super::{Every, Paid, Tolerance, add_days, detect, rose};

    const TOLERANCE: Tolerance = Tolerance {
        days: 3,
        percent: 15,
    };

    fn paid(day: Date, amount: i64) -> Paid {
        Paid {
            day,
            amount,
            account: None,
        }
    }

    // Example: INS-040/a.
    #[test]
    fn three_monthly_payments_give_the_next_day() {
        let history = [
            paid(date(2026, 3, 3), 9900),
            paid(date(2026, 2, 4), 9900),
            paid(date(2026, 1, 3), 9900),
        ];
        let found = detect(&history, TOLERANCE).unwrap().unwrap();
        assert_eq!(found.every, Every::Month);
        assert_eq!((found.usual, found.next), (9900, date(2026, 4, 3)));
        assert_eq!(detect(&history[..2], TOLERANCE).unwrap(), None);
    }

    // Verifies: INS-040.
    #[test]
    fn payments_within_the_tolerances_are_found_and_others_are_not() {
        let start = date(2024, 1, 10);
        for every in Every::ALL {
            for jitter in -3_i64..=3 {
                for percent in [0, 7, 15] {
                    let third = add_days(every.after(start, 2).unwrap(), jitter).unwrap();
                    let history = [
                        paid(third, 10_000),
                        paid(every.after(start, 1).unwrap(), 10_000 + 100 * percent),
                        paid(start, 10_000 - 100 * percent),
                    ];
                    // Jitter on the later side moves the interval of the last gap alone.
                    let found = detect(&history, TOLERANCE).unwrap();
                    assert_eq!(found.map(|f| f.every), Some(every), "{jitter} {percent}");
                }
            }
            let late = add_days(every.after(start, 2).unwrap(), 5).unwrap();
            let second = every.after(start, 1).unwrap();
            for wrong in [
                [paid(late, 100), paid(second, 100), paid(start, 100)],
                [
                    paid(every.after(start, 2).unwrap(), 100),
                    paid(second, 130),
                    paid(start, 100),
                ],
            ] {
                assert_eq!(detect(&wrong, TOLERANCE).unwrap(), None);
            }
        }
    }

    // Verifies: INS-041.
    #[test]
    fn a_rise_is_more_than_the_setting() {
        assert!(!rose(10_200, 10_000, 2));
        assert!(rose(10_201, 10_000, 2));
        assert!(!rose(9_000, 10_000, 0));
    }

    #[test]
    fn a_month_end_and_a_leap_day_stay_monthly() {
        let history = [
            paid(date(2024, 3, 31), 500),
            paid(date(2024, 2, 29), 500),
            paid(date(2024, 1, 31), 500),
        ];
        let found = detect(&history, TOLERANCE).unwrap().unwrap();
        assert_eq!((found.every, found.next), (Every::Month, date(2024, 4, 30)));
    }
}
