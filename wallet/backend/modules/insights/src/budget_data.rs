// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Budgets as they are stored, their figures and the alerts (`INS-031`, `INS-033`).

use jiff::civil::Date;
use kit_contract::UuidText;
use kit_db::Tx;
use kit_ids::PartyId;

use crate::bounds::{one_more, whole};
use crate::calendar::{date, month_end};
use crate::entries::{code, day, money};
use crate::gate::whole_history;
use crate::periods::{Period, Plan, Stored, month_start, periods};
use crate::queries::{Budgets, EndBudgets, Periods, Spent, StorePeriods};
use crate::{
    Fault, InsightBudget, InsightBudgetReached, InsightBudgetState, InsightEvent, InsightPeriod,
};

/// ID, category, currency, amount, period, day, from, to, carry over, state, created, version.
pub(crate) type Row = (
    String,
    String,
    String,
    i64,
    String,
    i16,
    Option<String>,
    Option<String>,
    bool,
    String,
    String,
    i64,
);

/// Budget, start, base, carried and the two alerts.
pub(crate) type PeriodRow = (String, String, i64, i64, bool, bool);

/// Day, category, currency and sum.
pub(crate) type SpentRow = (String, String, String, i64);

fn plan(row: &Row) -> Result<Plan, Fault> {
    let own = match (&row.6, &row.7) {
        (Some(from), Some(to)) => Some((date(from)?, date(to)?)),
        _ => None,
    };
    Ok(Plan {
        amount: row.3,
        own,
        start_day: i8::try_from(row.5).map_err(|_| Fault::Damaged("start day"))?,
        carry_over: row.8,
        created: date(&row.10)?,
    })
}

/// Whether a budget for `category` counts spending in `of`.
fn counts(category: &str, of: &str) -> bool {
    category == "total"
        || category == of
        || of.split_once('.').is_some_and(|(main, _)| main == category)
}

/// The days that the sums of these budgets are read for.
pub(crate) fn window(today: Date) -> Result<(String, String), Fault> {
    let first = crate::calendar::add_months(today.first_of_month(), -24)?;
    // An own period may reach up to two years ahead.
    let last = month_end(crate::calendar::add_months(today.first_of_month(), 25)?)?;
    Ok((first.to_string(), last.to_string()))
}

pub(crate) fn figures(
    row: &Row,
    stored: &[PeriodRow],
    spent: &[SpentRow],
    today: Date,
) -> Result<Vec<Period>, Fault> {
    let stored = stored
        .iter()
        .filter(|period| period.0 == row.0)
        .map(|period| {
            Ok(Stored {
                start: date(&period.1)?,
                base: period.2,
                carried: period.3,
            })
        })
        .collect::<Result<Vec<_>, Fault>>()?;
    let spending = spent
        .iter()
        .filter(|sum| sum.2 == row.2 && counts(&row.1, &sum.1))
        .map(|sum| Ok((date(&sum.0)?, sum.3)))
        .collect::<Result<Vec<_>, Fault>>()?;
    periods(&plan(row)?, &stored, &spending, today)
}

/// The budget with the figures of the period of today, or of its own period.
pub(crate) fn view(row: &Row, found: &[Period], today: Date) -> Result<InsightBudget, Fault> {
    let current = if let Some(period) = found.last() {
        *period
    } else {
        // A month that begins only later than today cannot be: it holds the day of creation.
        let plan = plan(row)?;
        let start = month_start(today, plan.start_day)?;
        Period {
            start,
            end: month_end(start)?,
            base: plan.amount,
            carried: 0,
            spent: 0,
        }
    };
    let over = row
        .7
        .as_deref()
        .map(date)
        .transpose()?
        .is_some_and(|to| to < today);
    let state = match row.9.as_str() {
        "ended" => InsightBudgetState::Ended,
        _ if over => InsightBudgetState::Ended,
        "active" => InsightBudgetState::Active,
        "paused" => InsightBudgetState::Paused,
        _ => return Err(Fault::Damaged("state")),
    };
    let currency = &row.2;
    Ok(InsightBudget {
        id: UuidText::parse(&row.0).map_err(|_| Fault::Damaged("budget"))?,
        category: (row.1 != "total").then(|| code(&row.1)).transpose()?,
        amount: money(currency, row.3)?,
        period: if row.4 == "custom" {
            InsightPeriod::Custom
        } else {
            InsightPeriod::Month
        },
        start_day: u32::try_from(row.5).map_err(|_| Fault::Damaged("start day"))?,
        period_start: day(&current.start.to_string())?,
        period_end: day(&current.end.to_string())?,
        carry_over: row.8,
        state,
        limit: money(currency, current.limit()?)?,
        carried: money(currency, current.carried)?,
        spent: money(currency, current.spent)?,
        etag: code(&row.11.to_string())?,
    })
}

#[derive(Default)]
struct Columns {
    budgets: Vec<String>,
    starts: Vec<String>,
    ends: Vec<String>,
    bases: Vec<i64>,
    carried: Vec<i64>,
    spent: Vec<i64>,
    a80: Vec<bool>,
    a100: Vec<bool>,
    alerts: Vec<(String, u32, String, i64, i64)>,
}

impl Columns {
    fn add(&mut self, row: &Row, period: Period, stored: &[PeriodRow]) -> Result<(), Fault> {
        let start = period.start.to_string();
        let before = stored.iter().find(|p| p.0 == row.0 && p.1 == start);
        let (had80, had100) = before.map_or((false, false), |p| (p.4, p.5));
        // Only an active budget warns; each threshold once for each period.
        let active = row.9 == "active";
        let new80 = active && !had80 && period.reached(80)?;
        let new100 = active && !had100 && period.reached(100)?;
        for (new, threshold) in [(new80, 80), (new100, 100)] {
            if new {
                let alert = (row.0.clone(), threshold, row.2.clone(), period.spent);
                self.alerts
                    .push((alert.0, alert.1, alert.2, alert.3, period.limit()?));
            }
        }
        self.budgets.push(row.0.clone());
        self.starts.push(start);
        self.ends.push(period.end.to_string());
        self.bases.push(period.base);
        self.carried.push(period.carried);
        self.spent.push(period.spent);
        self.a80.push(had80 || new80);
        self.a100.push(had100 || new100);
        Ok(())
    }
}

/// Computes every budget of a person again and publishes each threshold that is newly reached,
/// with the change that moved the spending. The status of the person is held by the caller.
pub(crate) async fn refresh(
    tx: &mut Tx<'_>,
    party: PartyId,
    number: i64,
    today: Date,
    bound: u32,
) -> Result<(), Fault> {
    let id = party.to_string();
    let budgets = tx.all::<Budgets>((&id,)).await?;
    // Half a history gives no sum, and a later refund would take an alert's reason away.
    if budgets.is_empty() || !whole_history(tx, &id).await? {
        return Ok(());
    }
    let stored = tx.all::<Periods>((&id,)).await?;
    let (from, to) = window(today)?;
    let spent = tx.all::<Spent>((&id, &from, &to, one_more(bound))).await?;
    let spent = whole(spent, bound)?;
    let mut columns = Columns::default();
    for row in &budgets {
        for period in figures(row, &stored, &spent, today)? {
            columns.add(row, period, &stored)?;
        }
    }
    let params = (
        &*id,
        number,
        &columns.budgets[..],
        &columns.starts[..],
        &columns.ends[..],
        &columns.bases[..],
        &columns.carried[..],
        &columns.spent[..],
        &columns.a80[..],
        &columns.a100[..],
    );
    tx.run::<StorePeriods>(params).await?;
    tx.run::<EndBudgets>((&id, &today.to_string())).await?;
    for (budget, threshold, currency, spent, limit) in columns.alerts {
        let event = InsightEvent::BudgetReached(InsightBudgetReached {
            party_id: party,
            budget_id: UuidText::parse(&budget).map_err(|_| Fault::Damaged("budget"))?,
            threshold,
            spent: money(&currency, spent)?,
            limit: money(&currency, limit)?,
        });
        kit_events::write(tx, &id, &event).await?;
    }
    Ok(())
}
