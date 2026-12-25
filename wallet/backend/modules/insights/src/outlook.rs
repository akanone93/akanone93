// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The forecast of one account from what is known now: the balance, what the sources say is to
//! come, the recurring payments and the spending of the last 90 days (`INS-042` to `INS-044`).

use std::collections::BTreeSet;

use jiff::civil::Date;
use kit_db::Context;
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, PartyId};
use kit_money::Money;

use crate::calendar::date;
use crate::project::{AHEAD, Day, project};
use crate::queries::{AccountStart, DailySpending};
use crate::recurring::{Every, add_days, days_between, near, similar};
use crate::recurring_data::Row;
use crate::{Direction, Fault, InsightModule, Source, Upcoming};

/// The days of history without which nothing is forecast (`INS-044`).
const LEAST_DAYS: i64 = 30;
/// The days whose spending makes the mean and the spread.
const WINDOW_DAYS: i64 = 90;

/// What was asked: whose account, with which balance, on which day.
#[derive(Clone, Copy)]
pub(crate) struct Ask<'a> {
    pub(crate) flow: &'static str,
    pub(crate) party: PartyId,
    pub(crate) account: &'a str,
    pub(crate) balance: Money,
    pub(crate) today: Date,
}

/// Too little history, or the thirty days with the names of what is missing.
pub(crate) enum Outlook {
    Soon(Date),
    Made(Vec<Day>, BTreeSet<&'static str>),
}

/// The day of the forecast on which an item counts. An outflow that is due already still has
/// to be paid and counts on the first day; an inflow that is late is not counted on.
fn place(item: &Upcoming, today: Date) -> Result<Option<(u32, i64)>, Fault> {
    let due = date(&item.due.to_string())?;
    let ahead = days_between(today, due)?;
    let amount = item.amount.minor_units();
    let (ahead, amount) = match item.direction {
        Direction::Out => (ahead.max(1), amount.checked_neg()),
        Direction::In => (ahead, Some(amount)),
    };
    let amount = amount.ok_or(Fault::Damaged("amount"))?;
    let day = u32::try_from(ahead).ok();
    Ok(day
        .filter(|day| (1..=AHEAD).contains(day))
        .map(|day| (day, amount)))
}

impl InsightModule {
    /// What every source says, and the names of those whose answer cannot be used: not joined,
    /// silent, slow, or holding an item of another person or of another form.
    async fn coming(&self, ask: Ask<'_>) -> Result<(Vec<Upcoming>, BTreeSet<&'static str>), Fault> {
        let until = add_days(ask.today, i64::from(AHEAD))?.to_string();
        let until = CalendarDate::parse(&until).map_err(|_| Fault::Damaged("day"))?;
        let mut items = Vec::new();
        let mut missing = BTreeSet::new();
        for source in Source::ALL {
            let joined = self.sources.iter().find(|(of, _)| *of == source);
            let Some((_, joined)) = joined else {
                missing.insert(source.code());
                continue;
            };
            self.boundaries.step_boundary(Boundary::new(
                ask.flow,
                source.code(),
                Moment::BeforeChange,
            ));
            let answer = joined.list_upcoming(ask.party, until);
            let Ok(answer) = self.in_time(answer).await else {
                missing.insert(source.code());
                continue;
            };
            for item in answer {
                let ours = item.party == ask.party;
                let here = item.account == ask.account;
                let formed = item.amount.minor_units() > 0
                    && item.amount.currency() == ask.balance.currency();
                if !ours || (here && !formed) {
                    missing.insert(source.code());
                } else if here {
                    items.push(item);
                }
            }
        }
        Ok((items, missing))
    }

    /// The occurrences of the recurring payments of this account in the thirty days, but for
    /// those that a source names already.
    fn repeating(
        &self,
        ask: Ask<'_>,
        series: &[Row],
        items: &[Upcoming],
    ) -> Result<Vec<(u32, i64)>, Fault> {
        let tolerance = self.settings.interval_tolerance_days;
        let percent = self.settings.amount_tolerance_percent;
        let person = ask.party.to_string();
        let mut known = Vec::new();
        for row in series {
            let counts = matches!(row.7.as_str(), "detected" | "confirmed")
                && row.8.as_deref() == Some(ask.account)
                && row.2 == ask.balance.currency().code();
            if !counts {
                continue;
            }
            let every = Every::of(&row.3)?;
            let next = date(&row.6)?;
            for step in 0..6 {
                let on = every.after(next, step)?;
                let ahead = days_between(ask.today, on)?;
                if ahead > i64::from(AHEAD) {
                    break;
                }
                // One that is later than the tolerance did not come.
                if ahead.saturating_add(i64::from(tolerance)) < 0 {
                    continue;
                }
                let mut named = false;
                for item in items.iter().filter(|i| i.direction == Direction::Out) {
                    let receiver = self.receiver(&person, item.counterparty.as_ref());
                    named |= receiver.as_deref() == Some(row.1.as_str())
                        && similar(item.amount.minor_units(), row.4, percent)
                        && near(date(&item.due.to_string())?, on, tolerance)?;
                }
                let day = u32::try_from(ahead.max(1)).map_err(|_| Fault::Damaged("day"))?;
                if !named {
                    let amount = row.4.checked_neg().ok_or(Fault::Damaged("amount"))?;
                    known.push((day, amount));
                }
            }
        }
        Ok(known)
    }

    /// The first day of the history of the account, and the sums of its spending days.
    async fn spending_days(
        &self,
        ctx: &mut Context,
        ask: Ask<'_>,
    ) -> Result<(Option<String>, Vec<i64>), Fault> {
        let person = ask.party.to_string();
        let account = ask.account.to_owned();
        let currency = ask.balance.currency().code();
        let from = add_days(ask.today, -WINDOW_DAYS)?.to_string();
        let to = add_days(ask.today, -1)?.to_string();
        let percent = i32::try_from(self.settings.amount_tolerance_percent)
            .map_err(|_| Fault::Damaged("setting"))?;
        ctx.read_boxed(|rx| {
            let (person, account) = (person.clone(), account.clone());
            let (from, to) = (from.clone(), to.clone());
            Box::pin(async move {
                let start = rx.optional::<AccountStart>((&person, &account)).await?;
                let params = (&*person, &*from, &*to, currency, &*account, percent);
                let rows = rx.all::<DailySpending>(params).await?;
                let sums = rows.into_iter().map(|row| row.0).collect();
                Ok::<_, Fault>((start.and_then(|row| row.0), sums))
            })
        })
        .await
    }

    pub(crate) async fn outlook(&self, ctx: &mut Context, ask: Ask<'_>) -> Result<Outlook, Fault> {
        let (start, daily) = self.spending_days(ctx, ask).await?;
        let start = start.as_deref().map(date).transpose()?;
        let history = match start {
            Some(start) => days_between(start, ask.today)?,
            None => 0,
        };
        if history < LEAST_DAYS {
            return Ok(Outlook::Soon(add_days(
                start.unwrap_or(ask.today),
                LEAST_DAYS,
            )?));
        }
        let series = self.series(ctx, ask.party).await?;
        let (items, missing) = self.coming(ask).await?;
        let mut known = self.repeating(ask, &series, &items)?;
        for item in &items {
            known.extend(place(item, ask.today)?);
        }
        let days = u32::try_from(history.min(WINDOW_DAYS)).map_err(|_| Fault::Damaged("day"))?;
        let made = project(ask.balance.minor_units(), &daily, days, &known)?;
        Ok(Outlook::Made(made, missing))
    }
}
