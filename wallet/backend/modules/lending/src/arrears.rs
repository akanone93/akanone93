// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the end of a day says of one loan: overdue or not, the class of its arrears and the
//! reminder that falls due (LND-080, LND-083).

use jiff::Unit;
use jiff::civil::Date;
use kit_contract::Code;
use kit_db::Tx;
use kit_events::write;
use kit_ids::BusinessDate;

use crate::fault::Fault;
use crate::loan::{Loan, read_loan};
use crate::offer::date;
use crate::penalty::oldest_unpaid;
use crate::product::Terms;
use crate::queries::{InsertReminder, MarkDay, SetArrears, SetState};
use crate::repayment::late;
use crate::{LendingEvent, LendingInstalmentDue, LendingOverdue};

fn class(days: u32) -> &'static str {
    match days {
        0 => "",
        1..=30 => "late_1_30",
        31..=60 => "late_31_60",
        61..=90 => "late_61_90",
        _ => "late_90_plus",
    }
}

fn days_between(from: Date, to: Date) -> Result<i32, Fault> {
    let span = from.until((Unit::Day, to)).map_err(|_| Fault::Damaged)?;
    Ok(span.get_days())
}

/// The pay date and total of the first instalment on or after `from` that is not paid.
fn upcoming(loan: &Loan, from: Date) -> Result<Option<(Date, i64)>, Fault> {
    let mut paid = loan.principal.saturating_sub(loan.outstanding);
    for line in &loan.schedule {
        let pay = date(&line.pay)?;
        paid = paid.saturating_sub(line.principal);
        if paid < 0 && pay >= from {
            let total = line.principal.saturating_add(line.interest);
            return Ok(Some((pay, total.saturating_add(line.fees))));
        }
    }
    Ok(None)
}

/// The step of the plan that a loan has reached.
pub(crate) struct Reached {
    /// The pay date that it counts from.
    pub(crate) anchor: Date,
    pub(crate) step: i32,
    /// The next instalment, where the step names one.
    ahead: Option<(Date, i64)>,
}

/// The step of the plan that is due; steps that a left out run passed over are not sent late.
pub(crate) fn reached(loan: &Loan, next: Date, terms: &Terms) -> Result<Option<Reached>, Fault> {
    let paused = loan.paused_until.as_deref().map(date).transpose()?;
    if loan.frozen || paused.is_some_and(|until| until >= next) {
        return Ok(None);
    }
    let ahead = upcoming(loan, next)?;
    let anchor = match oldest_unpaid(loan, next)? {
        Some(oldest) => Some(oldest),
        None => ahead.map(|(pay, _)| pay),
    };
    let Some(anchor) = anchor else {
        return Ok(None);
    };
    let relative = days_between(anchor, next)?;
    let plan = terms.reminder_plan.iter().copied();
    let step = plan.filter(|step| *step <= relative).max();
    Ok(step.map(|step| Reached {
        anchor,
        step,
        ahead: ahead.filter(|_| step <= 0),
    }))
}

/// Tells of the instalment that a new reminder names.
pub(crate) async fn tell_due(tx: &mut Tx<'_>, loan: &Loan, reached: &Reached) -> Result<(), Fault> {
    let Some((pay, total)) = reached.ahead else {
        return Ok(());
    };
    let event = LendingEvent::InstalmentDue(LendingInstalmentDue {
        loan_id: loan.id()?,
        party_id: loan.borrower()?,
        amount: loan.money(total)?,
        date: BusinessDate::parse(&pay.to_string()).map_err(|_| Fault::Damaged)?,
    });
    write(tx, &loan.id, &event).await?;
    Ok(())
}

/// Notes the step that is due, once for each loan, instalment and step.
async fn remind(tx: &mut Tx<'_>, loan: &Loan, next: Date, terms: &Terms) -> Result<(), Fault> {
    let Some(reached) = reached(loan, next, terms)? else {
        return Ok(());
    };
    let day = reached.anchor.to_string();
    let new = tx
        .optional::<InsertReminder>((&loan.id, &day, reached.step))
        .await?;
    if new.is_some() {
        tell_due(tx, loan, &reached).await?;
    }
    Ok(())
}

/// How a loan stands at the end of a day.
pub(crate) struct Standing {
    /// The state that it takes, if another.
    pub(crate) state: Option<&'static str>,
    pub(crate) days: i32,
    pub(crate) class: &'static str,
    /// It is late in a class that it was not in.
    pub(crate) worse: bool,
}

/// How the loan stands on the morning of `next`; amounts with an earlier pay date are late.
pub(crate) fn standing(loan: &Loan, next: Date) -> Result<Standing, Fault> {
    let is_late = late(loan, next)?;
    let days = match oldest_unpaid(loan, next)? {
        Some(oldest) if is_late => u32::try_from(days_between(oldest, next)?)
            .unwrap_or(0)
            .max(1),
        _ => u32::from(is_late),
    };
    let class = class(days);
    Ok(Standing {
        state: match (is_late, loan.state.as_str()) {
            (true, "active" | "restructured") => Some("overdue"),
            (false, "overdue") => Some("active"),
            _ => None,
        },
        days: i32::try_from(days).map_err(|_| Fault::Damaged)?,
        class,
        worse: is_late && loan.arrears_class.as_deref() != Some(class),
    })
}

/// Marks the loan as it stands at the end of `on`.
pub(crate) async fn settle_day(
    tx: &mut Tx<'_>,
    id: &str,
    on: Date,
    terms: &Terms,
) -> Result<(), Fault> {
    let loan = read_loan(tx, id).await?;
    let next = on.tomorrow().map_err(|_| Fault::Damaged)?;
    let stands = standing(&loan, next)?;
    if let Some(state) = stands.state {
        tx.run::<SetState>((id, state)).await?;
    }
    tx.run::<SetArrears>((id, stands.days, stands.class))
        .await?;
    if stands.worse {
        let owed = crate::accrual::unpaid(&loan, |pay| pay < next)?
            .saturating_add(loan.interest_due)
            .saturating_add(loan.penalty_due)
            .saturating_add(loan.costs_due);
        let event = LendingEvent::Overdue(LendingOverdue {
            loan_id: loan.id()?,
            party_id: loan.borrower()?,
            arrears_class: Code::parse(stands.class).map_err(|_| Fault::Damaged)?,
            amount: loan.money(owed)?,
        });
        write(tx, id, &event).await?;
    }
    let marked = read_loan(tx, id).await?;
    remind(tx, &marked, next, terms).await?;
    tx.run::<MarkDay>((id, &on.to_string())).await?;
    Ok(())
}
