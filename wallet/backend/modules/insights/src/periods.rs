// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The periods of a budget and what is carried from one to the next (`INS-030`, `INS-032`).

use jiff::civil::Date;

use crate::Fault;
use crate::calendar::add_months;

/// What a budget says about its periods.
pub(crate) struct Plan {
    pub(crate) amount: i64,
    /// The day on which a month begins, or the first and last day of an own period.
    pub(crate) own: Option<(Date, Date)>,
    pub(crate) start_day: i8,
    pub(crate) carry_over: bool,
    pub(crate) created: Date,
}

/// A period that was stored before.
pub(crate) struct Stored {
    pub(crate) start: Date,
    pub(crate) base: i64,
    pub(crate) carried: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Period {
    pub(crate) start: Date,
    pub(crate) end: Date,
    /// The amount of the budget for this period.
    pub(crate) base: i64,
    pub(crate) carried: i64,
    pub(crate) spent: i64,
}

impl Period {
    pub(crate) fn limit(self) -> Result<i64, Fault> {
        let limit = self.base.checked_add(self.carried);
        limit.ok_or(Fault::Damaged("limit"))
    }

    /// Whether the spending has reached this share of the limit.
    pub(crate) fn reached(self, percent: i64) -> Result<bool, Fault> {
        let spent = i128::from(self.spent).saturating_mul(100);
        Ok(spent >= i128::from(self.limit()?).saturating_mul(i128::from(percent)))
    }
}

/// The first day of the month that holds `day`, months beginning on `start_day`.
pub(crate) fn month_start(day: Date, start_day: i8) -> Result<Date, Fault> {
    let this = Date::new(day.year(), day.month(), start_day).map_err(|_| Fault::Damaged("day"))?;
    if day.day() >= start_day {
        Ok(this)
    } else {
        add_months(this, -1)
    }
}

/// The first and last day of each period up to the one of today, at most 24.
fn spans(plan: &Plan, today: Date) -> Result<Vec<(Date, Date)>, Fault> {
    if let Some(own) = plan.own {
        return Ok(vec![own]);
    }
    let current = month_start(today, plan.start_day)?;
    let mut start = month_start(plan.created, plan.start_day)?.max(add_months(current, -23)?);
    let mut found = Vec::new();
    while start <= current {
        let next = add_months(start, 1)?;
        let end = next.yesterday().map_err(|_| Fault::Damaged("day"))?;
        found.push((start, end));
        start = next;
    }
    Ok(found)
}

/// The periods with their figures from the spending of each day. A period that is over keeps
/// the amount that it had; what is left of a period is carried at most up to one amount, and
/// overspending is not carried.
pub(crate) fn periods(
    plan: &Plan,
    stored: &[Stored],
    spending: &[(Date, i64)],
    today: Date,
) -> Result<Vec<Period>, Fault> {
    let mut found: Vec<Period> = Vec::new();
    for (start, end) in spans(plan, today)? {
        let before = stored.iter().find(|period| period.start == start);
        let base = before
            .filter(|_| end < today)
            .map_or(plan.amount, |period| period.base);
        let carried = match found.last() {
            _ if !plan.carry_over => 0,
            Some(last) => last.limit()?.saturating_sub(last.spent).clamp(0, base),
            None => before.map_or(0, |period| period.carried.min(base)),
        };
        let spent = spending
            .iter()
            .filter(|(day, _)| *day >= start && *day <= end)
            .try_fold(0_i64, |sum, (_, amount)| sum.checked_add(*amount))
            .ok_or(Fault::Damaged("sum"))?;
        found.push(Period {
            start,
            end,
            base,
            carried,
            spent,
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test")]

    use jiff::civil::date;

    use super::{Plan, periods};

    // Verifies: INS-032.
    // Example: INS-032/a.
    #[test]
    fn what_is_left_is_carried_at_most_once_and_overspending_is_not() {
        let plan = Plan {
            amount: 1000,
            own: None,
            start_day: 1,
            carry_over: true,
            created: date(2026, 1, 10),
        };
        let spent = [(date(2026, 1, 12), 300)];
        let two = periods(&plan, &[], &spent, date(2026, 2, 2)).unwrap();
        assert_eq!(two[1].limit().unwrap(), 1700);
        // Nothing spent for two more months: still one amount at most.
        let four = periods(&plan, &[], &spent, date(2026, 4, 2)).unwrap();
        assert_eq!(four[3].limit().unwrap(), 2000);
        let over = [(date(2026, 1, 12), 1500)];
        let two = periods(&plan, &[], &over, date(2026, 2, 2)).unwrap();
        assert_eq!(two[1].limit().unwrap(), 1000);
    }
}
