// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A part repaid early keeps the instalment amount and shortens the term (LND-070).

use jiff::civil::Date;
use kit_db::Tx;

use crate::accrual::Rate;
use crate::fault::Fault;
use crate::loan::{Loan, read_loan};
use crate::offer::{Line, date};
use crate::queries::InsertReschedule;
use crate::schedule::{daily_interest, to_post};

/// The rows after a payment of principal before its time; nothing where none was paid early.
///
/// The rows that have fallen due stay. What was paid ahead stands as a row of that day. The
/// rest is repaid with the instalments as they were, so that the last ones drop out.
fn shortened(loan: &Loan, rate: Rate, on: Date) -> Result<Option<Vec<Line>>, Fault> {
    let mut rows = Vec::new();
    let mut ahead = Vec::new();
    let mut fallen = 0_i64;
    let mut from = date(loan.disbursed_on.as_deref().ok_or(Fault::Damaged)?)?;
    for line in &loan.schedule {
        let due = date(&line.due)?;
        if due <= on {
            fallen = fallen.saturating_add(line.principal);
            // A row of an earlier payment ahead starts no period.
            if line.interest > 0 || line.fees > 0 {
                from = due;
            }
            rows.push(line.clone());
        } else {
            ahead.push(line);
        }
    }
    let early = loan.principal.saturating_sub(loan.outstanding);
    let early = early.saturating_sub(fallen);
    if early <= 0 {
        return Ok(None);
    }
    let mut left = loan.outstanding;
    let mut number = u32::try_from(rows.len()).map_err(|_| Fault::Damaged)?;
    let day = on.to_string();
    number = number.saturating_add(1);
    rows.push(Line {
        n: number,
        due: day.clone(),
        pay: day,
        principal: early,
        interest: 0,
        fees: 0,
        outstanding: left,
        capped: false,
    });
    let count = ahead.len();
    for (index, line) in ahead.into_iter().enumerate() {
        if left == 0 {
            break;
        }
        let due = date(&line.due)?;
        let interest = match rate.0 {
            Some((yearly, count)) => {
                let days = count.days(from, due).map_err(|_| Fault::Damaged)?;
                let daily = daily_interest(left, yearly, count).map_err(|_| Fault::Damaged)?;
                let grown = daily.checked_mul(days.into()).ok_or(Fault::Damaged)?;
                let rounded = to_post(grown, 0).map_err(|_| Fault::Damaged)?;
                if line.capped {
                    rounded.min(line.interest)
                } else {
                    rounded
                }
            }
            None => line.interest,
        };
        let instalment = line.principal.saturating_add(line.interest);
        let last = index.saturating_add(1) == count;
        let principal = if last {
            left
        } else {
            instalment.saturating_sub(interest).clamp(0, left)
        };
        left = left.saturating_sub(principal);
        number = number.saturating_add(1);
        rows.push(Line {
            n: number,
            principal,
            interest,
            outstanding: left,
            ..line.clone()
        });
        from = due;
    }
    Ok(Some(rows))
}

/// Writes the shorter schedule of a running loan that was paid ahead of its time.
pub(crate) async fn shorten(tx: &mut Tx<'_>, id: &str, rate: Rate, on: Date) -> Result<(), Fault> {
    let loan = read_loan(tx, id).await?;
    if !matches!(loan.state.as_str(), "active" | "restructured") || loan.outstanding == 0 {
        return Ok(());
    }
    if let Some(rows) = shortened(&loan, rate, on)? {
        let rows = serde_json::to_string(&rows).map_err(|_| Fault::Damaged)?;
        tx.run::<InsertReschedule>((id, "prepayment", &rows))
            .await?;
    }
    Ok(())
}
