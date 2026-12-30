// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The management figures (RPT-053, RPT-054). Only those are given that the read models can
//! calculate exactly as the document defines them; a figure without data is left out, never
//! shown as zero. A group of fewer persons than `report.minGroupSize` is never shown.

use kit_contract::{Decimal, Token};
use kit_db::{Context, Rx};
use kit_money::{Currency, Money};

use crate::model::{code, instant, invalid};
use crate::queries as q;
use crate::{Fault, GetFiguresRequest, GetFiguresResponse, ReportFigure, ReportModule};

const BALANCES: &str = "ledger_balances";
const MOVEMENTS: &str = "movements";

/// The figures of balances: the account codes that are added and those that are taken off.
const OF_BALANCES: [(&str, &[&str], &[&str]); 6] = [
    ("float", &["2100"], &[]),
    (
        "customer_money",
        &[
            "2000", "2010", "2020", "2030", "2050", "2200", "2210", "2300", "2600",
        ],
        &[],
    ),
    ("open_points", &["2700"], &[]),
    ("money_in_transit", &["1200"], &[]),
    ("fee_income", &["4000"], &[]),
    (
        "net_revenue",
        &["4000", "4100", "4200"],
        &["5000", "5100", "5300", "5500"],
    ),
];

/// Completed movements of one currency, and of one type in a group.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Group {
    name: String,
    count: i64,
    sum: i64,
    /// At least so many persons.
    persons: i64,
}

impl Group {
    fn take(&mut self, other: &Self) -> Result<(), Fault> {
        let sum = |a: i64, b: i64| a.checked_add(b).ok_or(Fault::Damaged("total"));
        self.count = sum(self.count, other.count)?;
        self.sum = sum(self.sum, other.sum)?;
        // The same person may be in both: only the larger number is certain.
        self.persons = self.persons.max(other.persons);
        Ok(())
    }
}

/// Small groups become one, together with the smallest others until it is large enough;
/// if all together stay too small, nothing is shown.
fn combine(mut groups: Vec<Group>, least: i64) -> Result<Vec<Group>, Fault> {
    groups.sort_by(|a, b| (a.persons, &a.name).cmp(&(b.persons, &b.name)));
    if groups.first().is_none_or(|group| group.persons >= least) {
        return Ok(groups);
    }
    let mut other = Group {
        name: "other".to_owned(),
        count: 0,
        sum: 0,
        persons: 0,
    };
    let mut shown = Vec::new();
    for group in groups {
        if group.persons < least || other.persons < least {
            other.take(&group)?;
        } else {
            shown.push(group);
        }
    }
    if other.persons < least {
        return Ok(Vec::new());
    }
    shown.push(other);
    Ok(shown)
}

fn figure(
    name: &str,
    value: &str,
    source: &str,
    filter: &str,
    as_of: i64,
) -> Result<ReportFigure, Fault> {
    Ok(ReportFigure {
        code: code(name)?,
        value: Decimal::parse(value).map_err(|_| Fault::Damaged("value"))?,
        source: code(source)?,
        data_as_of: instant(as_of)?,
        filter: Token::parse(filter).map_err(|_| Fault::Damaged("filter"))?,
    })
}

fn amount(currency: &str, minor_units: i64) -> Result<String, Fault> {
    let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
    Ok(Money::new(currency, minor_units).to_decimal_text())
}

async fn of_balances(rx: &mut Rx<'_>) -> Result<Vec<ReportFigure>, Fault> {
    let Some((as_of,)) = rx.optional::<q::BalancesTime>(()).await? else {
        return Ok(Vec::new());
    };
    let rows = rx.all::<q::Balances>(()).await?;
    if rows.len() >= 1000 {
        return Err(Fault::Damaged("chart"));
    }
    let mut currencies: Vec<&str> = rows.iter().filter_map(|row| row.1.as_deref()).collect();
    currencies.dedup();
    let mut figures = Vec::new();
    for (name, added, taken) in OF_BALANCES {
        for currency in &currencies {
            let mut sum = None::<i64>;
            for (account, of, balance) in &rows {
                let sign = if added.contains(&account.as_str()) {
                    1
                } else if taken.contains(&account.as_str()) {
                    -1
                } else {
                    continue;
                };
                if of.as_deref() != Some(*currency) {
                    continue;
                }
                let part = balance.and_then(|b| b.checked_mul(sign));
                let part = part.ok_or(Fault::Damaged("total"))?;
                let new = sum.unwrap_or(0).checked_add(part);
                sum = Some(new.ok_or(Fault::Damaged("total"))?);
            }
            if let Some(sum) = sum {
                let value = amount(currency, sum)?;
                figures.push(figure(name, &value, BALANCES, currency, as_of)?);
            }
        }
    }
    Ok(figures)
}

type Row = (Option<String>, String, i64, Option<i64>, i64);

fn group((_, name, count, sum, persons): &Row) -> Group {
    Group {
        name: name.clone(),
        count: *count,
        sum: sum.unwrap_or(0),
        persons: *persons,
    }
}

/// Payment count and value of the 30 days up to the time of the data.
fn payments(currency: &str, group: &Group, as_of: i64) -> Result<[ReportFigure; 2], Fault> {
    let filter = if group.name.is_empty() {
        format!("{currency}.30d")
    } else {
        format!("{currency}.30d.{}", group.name)
    };
    let count = group.count.to_string();
    let value = amount(currency, group.sum)?;
    Ok([
        figure("payment_count", &count, MOVEMENTS, &filter, as_of)?,
        figure("payment_value", &value, MOVEMENTS, &filter, as_of)?,
    ])
}

/// The payments of each currency in total, or by movement type.
async fn of_movements(
    rx: &mut Rx<'_>,
    by_type: bool,
    least: i64,
) -> Result<Vec<ReportFigure>, Fault> {
    let Some((as_of,)) = rx.optional::<q::SetAsOf>((MOVEMENTS,)).await? else {
        return Ok(Vec::new());
    };
    let day = instant(as_of)?.to_string();
    let day = day.get(..10).ok_or(Fault::Damaged("date"))?;
    let totals = rx.all::<q::PaymentTotals>((day,)).await?;
    let groups = if by_type {
        rx.all::<q::PaymentGroups>((day,)).await?
    } else {
        Vec::new()
    };
    let mut figures = Vec::new();
    for total in &totals {
        let currency = total.0.as_deref().ok_or(Fault::Damaged("currency"))?;
        if total.4 < least {
            continue;
        }
        let shown = if by_type {
            let own = groups.iter().filter(|g| g.0.as_deref() == Some(currency));
            combine(own.map(group).collect(), least)?
        } else {
            vec![group(total)]
        };
        for one in &shown {
            figures.extend(payments(currency, one, as_of)?);
        }
    }
    Ok(figures)
}

impl ReportModule {
    pub(crate) async fn figures(
        &self,
        context: &mut Context,
        request: GetFiguresRequest,
    ) -> Result<GetFiguresResponse, Fault> {
        let by_type = match request.page.as_str() {
            "overview" => false,
            "payments" => true,
            _ => return Err(invalid("page")),
        };
        // No right for personal data is proven for this operation: small groups are always
        // combined.
        let least = i64::from(self.settings().min_group_size.clamp(10, 1000));
        let figures = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move {
                    let mut figures = Vec::new();
                    if !by_type {
                        figures = of_balances(rx).await?;
                    }
                    figures.extend(of_movements(rx, by_type, least).await?);
                    Ok(figures)
                })
            })
            .await?;
        Ok(GetFiguresResponse {
            figures,
            as_of: instant(self.now())?,
        })
    }
}
