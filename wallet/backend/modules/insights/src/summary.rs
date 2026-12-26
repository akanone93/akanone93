// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sums by currency, category and receiver, and the average of the three full months before
//! (`INS-020` to `INS-022`). Currencies are never added to each other.

use std::collections::{BTreeMap, BTreeSet};

use kit_money::Money;

use crate::entries::{code, direction, money, token};
use crate::{
    Fault, InsightCategoryAmount, InsightCurrencyView, InsightReceiverAmount, InsightTotals,
};

/// Month, currency, direction, category, receiver and sum.
pub(crate) type SumRow = (String, String, String, String, Option<String>, i64);

/// The sum of the month shown and of the three months before it.
#[derive(Clone, Copy, Default)]
struct Sum {
    now: i64,
    before: i64,
}

impl Sum {
    fn add(&mut self, amount: i64, is_now: bool) -> Result<(), Fault> {
        let to = if is_now {
            &mut self.now
        } else {
            &mut self.before
        };
        *to = to.checked_add(amount).ok_or(Fault::Damaged("sum"))?;
        Ok(())
    }

    /// The sum and, where a comparison is possible, the average and the difference.
    fn figures(
        self,
        currency: &str,
        compare: bool,
    ) -> Result<(Money, Option<Money>, Option<Money>), Fault> {
        let now = money(currency, self.now)?;
        if !compare {
            return Ok((now, None, None));
        }
        let average = self.before.checked_div(3).ok_or(Fault::Damaged("sum"))?;
        let difference = self.now.checked_sub(average).ok_or(Fault::Damaged("sum"))?;
        Ok((
            now,
            Some(money(currency, average)?),
            Some(money(currency, difference)?),
        ))
    }
}

#[derive(Default)]
struct Currency {
    spending: Sum,
    income: Sum,
    categories: BTreeMap<(String, String), Sum>,
    receivers: BTreeMap<(String, String), Sum>,
}

fn gather(
    rows: &[SumRow],
    month: &str,
    compare: bool,
) -> Result<BTreeMap<String, Currency>, Fault> {
    let mut found: BTreeMap<String, Currency> = BTreeMap::new();
    for (of, currency, way, category, receiver, amount) in rows {
        let is_now = of == month;
        if !is_now && !compare {
            continue;
        }
        let sums = found.entry(currency.clone()).or_default();
        let total = if way == "in" {
            &mut sums.income
        } else {
            &mut sums.spending
        };
        total.add(*amount, is_now)?;
        let main = category.split_once('.').map(|(main, _)| main);
        for name in main.into_iter().chain([category.as_str()]) {
            let key = (way.clone(), name.to_owned());
            sums.categories
                .entry(key)
                .or_default()
                .add(*amount, is_now)?;
        }
        if let Some(receiver) = receiver {
            let key = (way.clone(), receiver.clone());
            sums.receivers
                .entry(key)
                .or_default()
                .add(*amount, is_now)?;
        }
    }
    Ok(found)
}

pub(crate) fn views(
    rows: &[SumRow],
    month: &str,
    compare: bool,
) -> Result<Vec<InsightCurrencyView>, Fault> {
    let mut views = Vec::new();
    for (currency, sums) in gather(rows, month, compare)?.into_iter().take(50) {
        let (spending, average_spending, _) = sums.spending.figures(&currency, compare)?;
        let (income, average_income, _) = sums.income.figures(&currency, compare)?;
        let categories = sums.categories.iter().take(200).map(|((way, name), sum)| {
            let (amount, average, difference) = sum.figures(&currency, compare)?;
            Ok::<_, Fault>(InsightCategoryAmount {
                category: code(name)?,
                direction: direction(way)?,
                amount,
                average,
                difference,
            })
        });
        let mut largest: Vec<_> = sums.receivers.iter().collect();
        largest.sort_by_key(|(_, sum)| core::cmp::Reverse(sum.now));
        let receivers = largest.into_iter().take(100).map(|((way, key), sum)| {
            let (amount, average, difference) = sum.figures(&currency, compare)?;
            Ok::<_, Fault>(InsightReceiverAmount {
                receiver_key: token(key)?,
                direction: direction(way)?,
                amount,
                average,
                difference,
            })
        });
        views.push(InsightCurrencyView {
            spending,
            income,
            average_spending,
            average_income,
            categories: categories.collect::<Result<_, _>>()?,
            receivers: receivers.collect::<Result<_, _>>()?,
        });
    }
    Ok(views)
}

/// Spending and income of one month by currency.
pub(crate) fn totals(rows: &[SumRow], month: &str) -> Result<Vec<InsightTotals>, Fault> {
    let currencies: BTreeSet<&str> = rows.iter().map(|row| row.1.as_str()).collect();
    let found = gather(rows, month, false)?;
    currencies
        .into_iter()
        .take(50)
        .filter_map(|currency| found.get(currency).map(|sums| (currency, sums)))
        .map(|(currency, sums)| {
            Ok(InsightTotals {
                spending: money(currency, sums.spending.now)?,
                income: money(currency, sums.income.now)?,
            })
        })
        .collect()
}
