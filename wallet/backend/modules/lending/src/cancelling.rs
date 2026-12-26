// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.CancelLoan` (LND-071, LND-073): the quote of a notice, the money that comes back
//! for it, and a notice whose money did not come.

use std::sync::Arc;

use jiff::civil::Date;
use kit_contract::{Code, Principal};
use kit_db::{Cause, Context, Tx};
use kit_events::write;
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, MovementId, PartyId};
use kit_money::Money;

use crate::access::{Borrower, Wish};
use crate::fault::Fault;
use crate::loan::{Loan, read_loan};
use crate::offer::date;
use crate::once::Once;
use crate::ports::Received;
use crate::queries::{
    CancellationDone, CancelledBy, InsertCancellation, Lapse, LockBorrower, ReadCancellation, Told,
    Untold,
};
use crate::{
    CancelLoanRequest, CancelLoanResponse, LendingCancelled, LendingError, LendingEvent,
    LendingModule,
};

const PAGE: i64 = 100;

fn answer(loan: &Loan, total: i64, return_by: &str) -> Result<CancelLoanResponse, Fault> {
    Ok(CancelLoanResponse {
        total: loan.money(total)?,
        return_by: CalendarDate::parse(return_by).map_err(|_| Fault::Damaged)?,
    })
}

/// What a new notice asks to be paid back: what is owed of the principal, less the fee taken
/// at payout, plus the interest of the days used, and no other cost.
async fn notify(
    tx: &mut Tx<'_>,
    loan: &Loan,
    today: Date,
    interest: i64,
    days: u16,
) -> Result<CancelLoanResponse, Fault> {
    let paid_out_on = date(loan.disbursed_on.as_deref().ok_or(Fault::Damaged)?)?;
    let period = jiff::Span::new().days(i64::from(loan.cancellation_days));
    let last = paid_out_on
        .checked_add(period)
        .map_err(|_| Fault::Damaged)?;
    if today > last || !matches!(loan.state.as_str(), "active" | "overdue") {
        return Err(LendingError::CancellationPeriodOver.into());
    }
    let fee = loan.principal.saturating_sub(loan.paid_out);
    let total = loan.outstanding.saturating_sub(fee);
    let total = total.checked_add(interest).ok_or(Fault::Damaged)?;
    if total <= 0 {
        return Err(LendingError::CancellationPeriodOver.into());
    }
    let return_by = today
        .checked_add(jiff::Span::new().days(i64::from(days)))
        .map_err(|_| Fault::Damaged)?
        .to_string();
    let row = serde_json::json!({
        "loan_id": loan.id, "notice_on": today.to_string(), "return_by": return_by,
        "principal": loan.outstanding, "fee_back": fee, "interest": interest, "total": total,
    });
    tx.run::<InsertCancellation>((&row.to_string(),)).await?;
    answer(loan, total, &return_by)
}

impl LendingModule {
    pub(crate) async fn cancel(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &CancelLoanRequest,
        once: &Once,
    ) -> Result<CancelLoanResponse, Fault> {
        let who = Borrower::of(principal)?;
        self.check_right(who, Wish::Change).await?;
        let loan = self.loan(ctx, request.loan_id).await?;
        if who.id().to_string() != loan.borrower {
            return Err(Fault::not_found());
        }
        let (rate, terms, _) = self.rate(&loan).await?;
        if terms.connected {
            return Err(LendingError::CapabilityMissing.into());
        }
        let today = self.today()?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.CancelLoan",
            "notice",
            Moment::BeforeStoring,
        ));
        let days = terms.cancellation_return_days;
        ctx.transaction_boxed(Cause::operation("lending.CancelLoan"), |tx| {
            let (id, borrower, once) = (loan.id.clone(), loan.borrower.clone(), once.clone());
            Box::pin(async move {
                tx.optional::<LockBorrower>((&borrower,)).await?;
                if let Some(first) = once.first(tx).await? {
                    return Ok::<_, Fault>(first);
                }
                let loan = read_loan(tx, &id).await?;
                if matches!(loan.state.as_str(), "repaid" | "cancelled" | "written_off") {
                    return Err(LendingError::LoanClosed.into());
                }
                tx.run::<Lapse>((&today.to_string(),)).await?;
                let given = tx.optional::<ReadCancellation>((&id,)).await?;
                let made = match given {
                    // A notice that is open is answered again, not given twice.
                    Some((total, return_by, state)) if state == "open" => {
                        answer(&loan, total, &return_by)?
                    }
                    _ => {
                        let (_, settle) = crate::repayment::positions(&loan, rate, today)?;
                        notify(tx, &loan, today, settle.interest, days).await?
                    }
                };
                once.keep(tx, &made).await?;
                Ok(made)
            })
        })
        .await
    }

    /// Ends the loan for which the money of its notice has come, in full and in time.
    pub(crate) async fn cancelled(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        paid: &Received,
    ) -> Result<(), Fault> {
        let loan = self.loan(ctx, paid.loan).await?;
        if paid.amount.currency().code() != loan.currency {
            return Err(Fault::invalid("amount"));
        }
        let paid: Arc<(Money, Date)> = Arc::new((paid.amount, paid.authorised_on));
        self.boundaries.step_boundary(Boundary::new(
            "lending.Repayment",
            "cancel",
            Moment::BeforeStoring,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation("lending.Cancellation"), |tx| {
                let (id, borrower) = (loan.id.clone(), loan.borrower.clone());
                let (paid, movement) = (Arc::clone(&paid), movement.to_string());
                Box::pin(async move {
                    tx.optional::<LockBorrower>((&borrower,)).await?;
                    if tx.optional::<CancelledBy>((&movement,)).await?.is_some() {
                        return Ok::<_, Fault>(true);
                    }
                    let (amount, on) = (paid.0.minor_units(), paid.1.to_string());
                    let loan = read_loan(tx, &id).await?;
                    let open = matches!(loan.state.as_str(), "active" | "overdue");
                    let params = (&*id, &*movement, amount, &*on);
                    if !open || tx.run::<CancellationDone>(params).await? != 1 {
                        return Ok(false);
                    }
                    let event = LendingEvent::Cancelled(LendingCancelled {
                        loan_id: loan.id()?,
                        party_id: loan.borrower()?,
                        reason_code: Code::parse("withdrawal").map_err(|_| Fault::Damaged)?,
                    });
                    write(tx, &id, &event).await?;
                    Ok(true)
                })
            })
            .await?;
        if !done {
            // The money moved and fits no notice: a person looks at it, and it is asked again.
            self.outside
                .signals
                .raise("lending.cancellationMismatch", &movement.to_string());
            return Err(Fault::invalid("movement"));
        }
        Ok(())
    }

    /// Lets a notice lapse whose money did not come, and tells the borrower when a notice was
    /// taken and when it has lapsed (LND-073).
    pub(crate) async fn lapse_notices(&self, ctx: &mut Context) -> Result<(), Fault> {
        let today = self.today()?.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "lending.Upkeep",
            "lapse",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Lapse"), |tx| {
            let today = today.clone();
            Box::pin(async move {
                tx.run::<Lapse>((&today,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let untold = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Untold>((PAGE,)).await?) })
            })
            .await?;
        for (loan, notice, borrower, told) in untold {
            let borrower = PartyId::parse(&borrower).map_err(|_| Fault::Damaged)?;
            let template = if told {
                "cancellation_lapsed"
            } else {
                "cancellation_return"
            };
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "tell",
                Moment::BeforeSending,
            ));
            let key = format!("{loan}:{notice}:{template}");
            let reminders = &self.outside.reminders;
            if !reminders.remind(&key, borrower, template).await {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "told",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(Cause::operation("lending.Told"), |tx| {
                let (loan, notice) = (loan.clone(), notice.clone());
                Box::pin(async move {
                    tx.run::<Told>((&loan, &notice, told)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}
