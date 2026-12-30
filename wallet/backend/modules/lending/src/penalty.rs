// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Penalties (LND-082): per day after the grace days, on overdue principal and interest only,
//! never above the cap. The database holds the bounds again.

use jiff::Unit;
use jiff::civil::Date;
use kit_db::Tx;
use kit_money::Ppm;

use crate::accrual::unpaid;
use crate::fault::Fault;
use crate::loan::Loan;
use crate::offer::date;
use crate::product::Product;
use crate::queries::{Charity, InsertPenalty, PenaltyAt};

const PARTS: u128 = 1_000_000;

/// What a product charges for being late.
#[derive(Clone, Copy)]
pub(crate) struct Penalty {
    daily: Ppm,
    cap: Ppm,
    grace: u16,
    charity: bool,
}

impl Penalty {
    pub(crate) fn of(product: &Product) -> Self {
        Self {
            daily: product.penalty_daily,
            cap: product.penalty_cap,
            grace: product.grace_days,
            charity: product.islamic,
        }
    }
}

/// One row of penalty to write.
pub(crate) struct Charge {
    on: Date,
    base: i64,
    cap: i64,
    fraction: u128,
    pub(crate) amount: i64,
    total: i64,
}

fn parts(value: Ppm) -> Result<u128, Fault> {
    u128::try_from(value.parts()).map_err(|_| Fault::Damaged)
}

/// Rounds a number of millionths half to even.
pub(crate) fn half_even(millionths: u128) -> Result<i64, Fault> {
    let (whole, rest) = (millionths / PARTS, millionths % PARTS);
    let up = rest > PARTS / 2 || (rest == PARTS / 2 && whole % 2 == 1);
    i64::try_from(whole.saturating_add(u128::from(up))).map_err(|_| Fault::Damaged)
}

/// The oldest pay date before `before` of which principal or interest is unpaid (LND-080).
pub(crate) fn oldest_unpaid(loan: &Loan, before: Date) -> Result<Option<Date>, Fault> {
    let mut paid = loan.principal.saturating_sub(loan.outstanding);
    let mut principal = None;
    for line in &loan.schedule {
        let pay = date(&line.pay)?;
        paid = paid.saturating_sub(line.principal);
        if paid < 0 && pay < before {
            principal = Some(pay);
            break;
        }
    }
    // Interest that is not of the running period, newest instalment first.
    let mut rest = loan.interest_due.saturating_sub(loan.period_posted);
    let mut interest = None;
    for line in loan.schedule.iter().rev() {
        let pay = date(&line.pay)?;
        if pay < before && rest > 0 {
            interest = Some(pay);
            rest = rest.saturating_sub(line.interest);
        }
    }
    Ok(principal.into_iter().chain(interest).min())
}

/// Principal and interest whose grace had ended on `from`.
fn overdue(loan: &Loan, grace: u16, from: Date) -> Result<i64, Fault> {
    let after = |pay: Date| {
        let end = pay.checked_add(jiff::Span::new().days(i64::from(grace)));
        end.is_ok_and(|end| end <= from)
    };
    let principal = unpaid(loan, after)?;
    let interest = loan.interest_due.saturating_sub(loan.period_posted).max(0);
    Ok(principal.saturating_add(interest))
}

/// The penalty from the day up to which it was charged to `to`; nothing where none may arise.
pub(crate) fn charge(loan: &Loan, rule: Penalty, to: Date) -> Result<Option<Charge>, Fault> {
    let running = matches!(loan.state.as_str(), "active" | "overdue" | "restructured");
    if !running || loan.frozen || loan.penalty_stopped {
        return Ok(None);
    }
    let Some(oldest) = oldest_unpaid(loan, to)? else {
        return Ok(None);
    };
    let grace = jiff::Span::new().days(i64::from(rule.grace));
    let mut from = oldest.checked_add(grace).map_err(|_| Fault::Damaged)?;
    for known in [&loan.penalty_to, &loan.paused_until].into_iter().flatten() {
        from = from.max(date(known)?);
    }
    let span = from.until((Unit::Day, to)).map_err(|_| Fault::Damaged)?;
    let days = u128::try_from(span.get_days()).unwrap_or(0);
    if days == 0 {
        return Ok(None);
    }
    let base = overdue(loan, rule.grace, from)?;
    let owed = u128::try_from(base).map_err(|_| Fault::Damaged)?;
    // The cap is a share of what is overdue at the end; the penalty grows only on what was
    // overdue for all of the days.
    let all = overdue(loan, rule.grace, to)?;
    let share = u128::try_from(all).map_err(|_| Fault::Damaged)?;
    let cap = half_even(share.checked_mul(parts(rule.cap)?).ok_or(Fault::Damaged)?)?.min(all);
    let daily = owed.checked_mul(parts(rule.daily)?).ok_or(Fault::Damaged)?;
    let grown = daily.checked_mul(days).ok_or(Fault::Damaged)?;
    let before = loan.penalty_fraction.as_deref().unwrap_or("0");
    let before: u128 = before.parse().map_err(|_| Fault::Damaged)?;
    let fraction = before.checked_add(grown).ok_or(Fault::Damaged)?;
    let wanted = half_even(fraction)?.saturating_sub(loan.penalty_total);
    let room = cap.saturating_sub(loan.penalty_total);
    let amount = wanted.min(room).max(0);
    let total = loan.penalty_total.saturating_add(amount);
    // What the cap cut off is forgotten, so that no later day charges it.
    let fraction = if amount < wanted {
        u128::try_from(total)
            .map_err(|_| Fault::Damaged)?
            .saturating_mul(PARTS)
    } else {
        fraction
    };
    Ok(Some(Charge {
        on: to,
        base: all,
        cap,
        fraction,
        amount,
        total,
    }))
}

/// Writes the penalty up to `to`, under the lock of the borrower.
pub(crate) async fn penalise(
    tx: &mut Tx<'_>,
    loan: &Loan,
    rule: Penalty,
    to: Date,
) -> Result<(), Fault> {
    let Some(made) = charge(loan, rule, to)? else {
        return Ok(());
    };
    let row = serde_json::json!({
        "loan_id": loan.id, "business_date": made.on.to_string(), "base": made.base,
        "cap": made.cap, "fraction": made.fraction.to_string(), "amount": made.amount,
        "total": made.total, "correction": false, "charity": rule.charity,
    });
    tx.run::<InsertPenalty>((&row.to_string(),)).await?;
    Ok(())
}

/// Takes back what was charged for days after `on`, as far as it is still owed (LND-066).
pub(crate) async fn take_back(tx: &mut Tx<'_>, loan: &Loan, on: Date) -> Result<(), Fault> {
    let Some(to) = loan.penalty_to.as_deref() else {
        return Ok(());
    };
    // What was written off stays as it was signed.
    if date(to)? <= on || loan.state == "written_off" {
        return Ok(());
    }
    let kept = tx
        .optional::<PenaltyAt>((&loan.id, &on.to_string()))
        .await?;
    let (fraction, total) = kept.unwrap_or_else(|| ("0".to_owned(), 0));
    let amount = total
        .saturating_sub(loan.penalty_total)
        .min(0)
        .max(0_i64.saturating_sub(loan.penalty_due));
    let total = loan.penalty_total.saturating_add(amount);
    let charity = tx.optional::<Charity>((&loan.id,)).await?.is_some();
    let row = serde_json::json!({
        "loan_id": loan.id, "business_date": on.to_string(), "base": 0, "cap": 0,
        "fraction": fraction, "amount": amount, "total": total, "correction": true,
        "charity": charity,
    });
    tx.run::<InsertPenalty>((&row.to_string(),)).await?;
    Ok(())
}
