// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which reports are made and owed without anybody asking (RPT-022, RPT-030): the periods of
//! each plan of the release around today. The values are made anew with each day.

use kit_ids::{BusinessDate, CalendarDate, Instant};
use reporting::{Due, Obligation, ReportPeriod, Scheduled};
use rulings::{DueRule, Plan};
use standing::{House, Place};

/// The calendar of the institution.
pub(crate) trait Days {
    /// The local day.
    fn today(&self, now: Instant) -> CalendarDate;
    /// The day so many business days later.
    fn later(&self, from: CalendarDate, business_days: u16) -> Option<CalendarDate>;
    /// The day so many business days earlier.
    fn earlier(&self, from: CalendarDate, business_days: u16) -> Option<CalendarDate>;
    /// The first moment of a day.
    fn starts(&self, day: CalendarDate) -> Option<Instant>;
}

impl Days for House {
    fn today(&self, now: Instant) -> CalendarDate {
        self.now(now).0
    }
    fn later(&self, from: CalendarDate, business_days: u16) -> Option<CalendarDate> {
        Place::later(self, from, business_days)
    }
    fn earlier(&self, from: CalendarDate, business_days: u16) -> Option<CalendarDate> {
        Place::earlier(self, from, business_days)
    }
    fn starts(&self, day: CalendarDate) -> Option<Instant> {
        Place::starts(self, day)
    }
}

/// The first and the last day of a period.
type Period = (CalendarDate, CalendarDate);

fn date(year: u16, month: u16) -> Option<CalendarDate> {
    CalendarDate::parse(&format!("{year:04}-{month:02}-01")).ok()
}

/// The period of this kind in which a day lies; nothing for a range.
fn period(kind: ReportPeriod, day: CalendarDate) -> Option<Period> {
    let text = day.to_string();
    let mut parts = text.split('-').map(str::parse::<u16>);
    let (year, month) = (parts.next()?.ok()?, parts.next()?.ok()?);
    // The months of one period; the first of them begins it.
    let months = |count: u16| {
        let begun = month
            .checked_sub(1)?
            .checked_div(count)?
            .checked_mul(count)?;
        let next = begun.checked_add(count)?;
        let first = date(year, begun.checked_add(1)?)?;
        let after = if next >= 12 {
            date(year.checked_add(1)?, 1)?
        } else {
            date(year, next.checked_add(1)?)?
        };
        Some((first, after.plus_days(-1)?))
    };
    match kind {
        ReportPeriod::Day => Some((day, day)),
        ReportPeriod::Week => {
            let first = day.plus_days(i32::from(day.weekday()).checked_neg()?.checked_add(1)?)?;
            Some((first, first.plus_days(6)?))
        }
        ReportPeriod::Month => months(1),
        ReportPeriod::Quarter => months(3),
        ReportPeriod::Year => months(12),
        ReportPeriod::Range => None,
    }
}

/// The newest period that has ended before this day.
fn ended(kind: ReportPeriod, today: CalendarDate) -> Option<Period> {
    period(kind, period(kind, today)?.0.plus_days(-1)?)
}

/// The run of each scheduled report for the newest period that has ended.
pub(crate) fn scheduled(plans: &[Plan], today: CalendarDate) -> Vec<Scheduled> {
    let plans = plans.iter().filter(|plan| plan.scheduled);
    let runs = plans.filter_map(|plan| {
        let (from, to) = ended(plan.period, today)?;
        Some(Scheduled {
            definition_code: plan.code.clone(),
            from: BusinessDate::parse(&from.to_string()).ok()?,
            to: BusinessDate::parse(&to.to_string()).ok()?,
        })
    });
    runs.collect()
}

/// When the return about a period that ends on this day is due, and when its owner is told.
fn due(rule: &DueRule, house: &impl Days, end: CalendarDate, remind: u16) -> Option<Due> {
    let last = if rule.business {
        house.later(end, rule.days)?
    } else {
        end.plus_days(rule.days.into())?
    };
    Some(Due {
        // The last day counts to its end.
        at: house.starts(last.plus_days(1)?)?,
        remind_at: house.starts(house.earlier(last, remind)?)?,
    })
}

/// The returns that are owed from now on: about the periods that have ended and the one that
/// runs. What was due before a plan came into force is not owed by it.
pub(crate) fn owed(
    plans: &[Plan],
    house: &impl Days,
    now: Instant,
    remind: u16,
) -> Vec<Obligation> {
    let today = house.today(now);
    let owed = plans.iter().filter_map(|plan| {
        let rule = plan.due.as_ref()?;
        let running = period(plan.period, today)?;
        // A long time limit can reach over several periods.
        let mut periods = vec![running];
        while periods.len() < 400 {
            let first = periods.last()?.0;
            let before = period(plan.period, first.plus_days(-1)?)?;
            if due(rule, house, before.1, remind)?.at <= now {
                break;
            }
            periods.push(before);
        }
        let due = periods
            .iter()
            .map(|(_, end)| due(rule, house, *end, remind));
        Some(Obligation {
            code: plan.code.clone(),
            definition_code: plan.code.clone(),
            due: due.collect::<Option<_>>()?,
        })
    });
    owed.collect()
}

/// The entries of the country pack that no plan answers.
pub(crate) fn uncovered(asked: &[String], plans: &[Plan]) -> Vec<String> {
    let covers = |entry: &String| {
        let mut rules = plans.iter().filter_map(|plan| plan.due.as_ref());
        rules.any(|rule| rule.covers.as_ref() == Some(entry))
    };
    let open = asked
        .iter()
        .filter(|entry| *entry != "none" && !covers(entry));
    open.cloned().collect()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "a test fails loudly"
    )]

    use super::*;

    fn day(text: &str) -> CalendarDate {
        CalendarDate::parse(text).unwrap()
    }

    /// A country without holidays that rests on Saturday and Sunday, in the world time.
    struct Plain;

    impl Plain {
        fn walk(mut from: CalendarDate, mut left: u16, step: i32) -> Option<CalendarDate> {
            while left > 0 {
                from = from.plus_days(step)?;
                left = left.saturating_sub(u16::from(from.weekday() < 6));
            }
            Some(from)
        }
    }

    impl Days for Plain {
        fn today(&self, now: Instant) -> CalendarDate {
            day(&now.to_string()[..10])
        }
        fn later(&self, from: CalendarDate, days: u16) -> Option<CalendarDate> {
            Self::walk(from, days, 1)
        }
        fn earlier(&self, from: CalendarDate, days: u16) -> Option<CalendarDate> {
            Self::walk(from, days, -1)
        }
        fn starts(&self, day: CalendarDate) -> Option<Instant> {
            Instant::parse(&format!("{day}T00:00:00.000Z")).ok()
        }
    }

    fn plan(period: ReportPeriod, days: u16, business: bool) -> Plan {
        Plan {
            code: "own".to_owned(),
            period,
            scheduled: true,
            due: Some(DueRule {
                days,
                business,
                covers: Some("monthly_5th".to_owned()),
            }),
        }
    }

    // Verifies: RPT-022.
    #[test]
    fn a_scheduled_report_is_about_the_newest_period_that_has_ended() {
        let of = |kind, today| {
            let run = scheduled(&[plan(kind, 1, false)], day(today)).remove(0);
            (run.from.to_string(), run.to.to_string())
        };
        for (kind, today, from, to) in [
            (ReportPeriod::Day, "2027-01-01", "2026-12-31", "2026-12-31"),
            (ReportPeriod::Week, "2027-01-04", "2026-12-28", "2027-01-03"),
            (ReportPeriod::Week, "2027-01-03", "2026-12-21", "2026-12-27"),
            (
                ReportPeriod::Month,
                "2028-03-31",
                "2028-02-01",
                "2028-02-29",
            ),
            (
                ReportPeriod::Quarter,
                "2027-01-01",
                "2026-10-01",
                "2026-12-31",
            ),
            (
                ReportPeriod::Quarter,
                "2027-12-31",
                "2027-07-01",
                "2027-09-30",
            ),
            (ReportPeriod::Year, "2027-06-01", "2026-01-01", "2026-12-31"),
        ] {
            assert_eq!(of(kind, today), (from.to_owned(), to.to_owned()), "{today}");
        }
        assert!(scheduled(&[plan(ReportPeriod::Range, 1, false)], day("2027-01-01")).is_empty());
    }

    // Verifies: RPT-030, RPT-035.
    #[test]
    fn a_return_is_owed_to_the_end_of_its_last_day_and_told_before() {
        let at = |text: &str| Instant::parse(text).unwrap();
        let owed = |plan: Plan, now: &str| {
            let all = owed(&[plan], &Plain, at(now), 3).remove(0).due;
            let all = all.iter().map(|one| {
                let day = |at: Instant| at.to_string()[..10].to_owned();
                (day(one.at), day(one.remind_at))
            });
            all.collect::<Vec<_>>()
        };
        let pair = |one: &str, two: &str| (one.to_owned(), two.to_owned());
        // January 2027 begins on a Friday: the fifth business day is the 7th.
        let month = || plan(ReportPeriod::Month, 5, true);
        let found = owed(month(), "2027-01-07T23:59:59.000Z");
        let key = "report.reminderBefore";
        assert_eq!(found[1], pair("2027-01-08", "2027-01-04"), "{key}");
        assert_eq!(found.len(), 2);
        // Once that day is over, only the running month is left.
        assert_eq!(owed(month(), "2027-01-08T00:00:00.000Z").len(), 1);
        // A time limit longer than the period: several returns are owed at once.
        assert_eq!(
            owed(
                plan(ReportPeriod::Month, 75, false),
                "2027-01-07T00:00:00.000Z"
            )
            .len(),
            4
        );
    }

    // Verifies: CFG-113.
    #[test]
    fn a_duty_of_the_country_without_a_report_is_named() {
        let asked = ["monthly_5th".to_owned(), "weekly_sunday".to_owned()];
        let plans = [plan(ReportPeriod::Month, 5, true)];
        let key = "reporting.calendar";
        assert_eq!(uncovered(&asked, &plans), ["weekly_sunday"], "{key}");
        assert_eq!(uncovered(&["none".to_owned()], &[]), [""; 0]);
    }
}
