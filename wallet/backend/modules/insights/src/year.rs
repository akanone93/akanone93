// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `insight.GetYearSummary`: a year by month and main category, the months of expenses that
//! savings and wallet balances cover, and the tips offered (`INS-060`, `INS-061`).

use std::collections::BTreeMap;

use jiff::civil::Date;
use kit_contract::{Admitted, Code};
use kit_db::Context;
use kit_ids::PartyId;

use crate::bounds::{one_more, whole};
use crate::calendar::{add_months, date};
use crate::entries::{code, day, direction, money};
use crate::gate::require;
use crate::module::session_party;
use crate::queries::{HistoryStart, MonthSums, Tips};
use crate::summary::SumRow;
use crate::{
    Fault, GetYearSummaryRequest, GetYearSummaryResponse, Holding, InsightCategoryAmount,
    InsightError, InsightModule, InsightMonthView, InsightState, InsightTotals, OwnAccount, op,
};

fn add(to: &mut i64, amount: i64) -> Result<(), Fault> {
    *to = to.checked_add(amount).ok_or(Fault::Damaged("sum"))?;
    Ok(())
}

/// Spending and income of the year by currency.
fn year_totals(rows: &[SumRow]) -> Result<Vec<InsightTotals>, Fault> {
    let mut found: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    for (_, currency, way, _, _, amount) in rows {
        let sums = found.entry(currency).or_default();
        let to = if way == "in" {
            &mut sums.1
        } else {
            &mut sums.0
        };
        add(to, *amount)?;
    }
    found
        .into_iter()
        .map(|(currency, (spending, income))| {
            Ok(InsightTotals {
                spending: money(currency, spending)?,
                income: money(currency, income)?,
            })
        })
        .collect()
}

fn months(rows: &[SumRow]) -> Result<Vec<InsightMonthView>, Fault> {
    let mut found: BTreeMap<&str, BTreeMap<(&str, &str, &str), i64>> = BTreeMap::new();
    for (month, currency, way, category, _, amount) in rows {
        let main = category
            .split_once('.')
            .map_or(&**category, |(main, _)| main);
        let sums = found.entry(month).or_default();
        add(sums.entry((way, main, currency)).or_default(), *amount)?;
    }
    found
        .into_iter()
        .map(|(month, sums)| {
            let categories = sums
                .into_iter()
                .map(|((way, category, currency), amount)| {
                    Ok(InsightCategoryAmount {
                        category: code(category)?,
                        direction: direction(way)?,
                        amount: money(currency, amount)?,
                        average: None,
                        difference: None,
                    })
                })
                .collect::<Result<_, Fault>>()?;
            Ok(InsightMonthView {
                month: day(month)?,
                categories,
            })
        })
        .collect()
}

/// Balance divided by the mean month of six months, in tenths, half up.
fn tenths(balance: i64, spent_in_six: i64) -> Option<u32> {
    let spent = i128::from(spent_in_six);
    if spent <= 0 {
        return None;
    }
    let balance = i128::from(balance.max(0)).checked_mul(60)?;
    let rounded = balance.checked_add(spent / 2)?.checked_div(spent)?;
    u32::try_from(rounded).ok()
}

/// The sum of the savings and wallet balances in one currency; nothing where one of them
/// cannot be read now.
fn saved(accounts: &[OwnAccount], currency: kit_money::Currency) -> Option<i64> {
    let mut sum = 0_i64;
    for account in accounts.iter().filter(|a| a.holding != Holding::Other) {
        let balance = account.balance.filter(|b| b.current)?;
        if balance.amount.currency() == currency {
            sum = sum.checked_add(balance.amount.minor_units())?;
        }
    }
    Some(sum)
}

impl InsightModule {
    async fn sums(
        &self,
        ctx: &mut Context,
        party: &str,
        from: Date,
        to: Date,
    ) -> Result<Vec<SumRow>, Fault> {
        let bound = self.settings.sum_rows;
        let (party, from, to) = (party.to_owned(), from.to_string(), to.to_string());
        let rows = ctx
            .read_boxed(|rx| {
                let (party, from, to) = (party.clone(), from.clone(), to.clone());
                Box::pin(async move {
                    let params = (&*party, &*from, &*to, one_more(bound));
                    Ok::<_, Fault>(rx.all::<MonthSums>(params).await?)
                })
            })
            .await?;
        whole(rows, bound)
    }

    /// Nothing where the history does not hold six full months, a balance is unknown or
    /// nothing was spent: no figure is better than a wrong one.
    async fn saved_months(&self, ctx: &mut Context, party: PartyId) -> Result<Option<u32>, Fault> {
        let person = party.to_string();
        let start = ctx
            .read_boxed(|rx| {
                let person = person.clone();
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<HistoryStart>((&person,)).await?) },
                )
            })
            .await?;
        let first = self.today()?.first_of_month();
        let from = add_months(first, -6)?;
        match start {
            Some((start,)) if date(&start)? <= from => {}
            _ => return Ok(None),
        }
        let currency = self.settings.currency;
        let Ok(accounts) = self.in_time(self.others.accounts(party)).await else {
            return Ok(None);
        };
        let Some(balance) = saved(&accounts, currency) else {
            return Ok(None);
        };
        let to = first.yesterday().map_err(|_| Fault::Damaged("day"))?;
        let mut spent = 0_i64;
        for row in self.sums(ctx, &person, from, to).await? {
            if row.1 == currency.code() && row.2 == "out" {
                add(&mut spent, row.5)?;
            }
        }
        Ok(tenths(balance, spent))
    }

    async fn offered(&self, ctx: &mut Context, party: &str) -> Result<Vec<Code>, Fault> {
        let (party, today) = (party.to_owned(), self.today()?.to_string());
        let rows = ctx
            .read_boxed(|rx| {
                let (party, today) = (party.clone(), today.clone());
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Tips>((&party, &today)).await?) })
            })
            .await?;
        // Only tips that the person did not hide and whose rule still stands.
        let rules = &self.settings.tip_rules.rules;
        rows.iter()
            .filter(|row| !row.2 && rules.iter().any(|rule| rule.code == row.0))
            .take(20)
            .map(|row| code(&row.0))
            .collect()
    }

    pub(crate) async fn year(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetYearSummary>,
        request: &GetYearSummaryRequest,
    ) -> Result<GetYearSummaryResponse, Fault> {
        let party = session_party(admitted)?;
        let person = party.to_string();
        let standing = self.standing("insight.GetYearSummary", party).await;
        let found = self.analysis(ctx, &person).await?;
        let number = require(&found, standing)?;
        if found.state != InsightState::Ready {
            return Err(InsightError::NotReady.into());
        }
        let now = self.today()?.year();
        let year = i16::try_from(request.year)
            .ok()
            .filter(|year| (now.saturating_sub(10)..=now).contains(year))
            .ok_or(Fault::invalid("year"))?;
        let damaged = |_| Fault::Damaged("day");
        let from = Date::new(year, 1, 1).map_err(damaged)?;
        let to = Date::new(year, 12, 31).map_err(damaged)?;
        let rows = self.sums(ctx, &person, from, to).await?;
        let saved_months_tenths = self.saved_months(ctx, party).await?;
        let tip_codes = self.offered(ctx, &person).await?;
        // The accounts were asked: the consent may have ended since.
        self.still(ctx, "insight.GetYearSummary", party, number)
            .await?;
        Ok(GetYearSummaryResponse {
            totals: year_totals(&rows)?,
            saved_months_tenths,
            tip_codes,
            months: months(&rows)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::tenths;

    // Verifies: INS-060.
    #[test]
    fn saved_months_have_one_decimal() {
        assert_eq!(tenths(150_000, 600_000), Some(15));
        assert_eq!(tenths(104_999, 600_000), Some(10));
        assert_eq!(tenths(105_000, 600_000), Some(11));
        assert_eq!(tenths(-5, 600_000), Some(0));
        assert_eq!(tenths(100, 0), None);
    }
}
