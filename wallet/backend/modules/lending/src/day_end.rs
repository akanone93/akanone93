// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.RunDayEnd` (LND-080..083, LND-120): each loan once for each business date, under
//! the lock of its borrower. A run that stops is run again and goes on.

use std::sync::Arc;

use jiff::civil::Date;
use kit_contract::Refusal;
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::CalendarDate;

use crate::arrears::settle_day;
use crate::fault::{Fault, refusal};
use crate::loan::{Loan, read_loan};
use crate::offer::date;
use crate::once::Once;
use crate::penalty::penalise;
use crate::product::Terms;
use crate::queries::{DueLoans, LockBorrower};
use crate::repayment::{rate_of, write_accrual};
use crate::{LendingError, LendingModule, RunDayEndRequest, RunDayEndResponse};

/// The loans that are read at once: eight transactions beside one another.
const PAGE: i64 = 400;

/// What a day does to a loan that waits for it, under the lock of its borrower.
pub(crate) async fn day_work(
    tx: &mut Tx<'_>,
    loan: Loan,
    on: Date,
    terms: &Terms,
) -> Result<(), Fault> {
    let id = loan.id.clone();
    let product = terms.version(&loan.product_code, loan.product_version);
    let product = product.ok_or(LendingError::ProductNotAvailable)?;
    let rate = rate_of(product);
    let loan = if crate::advance::fall_due(tx, &loan, product, on).await? {
        read_loan(tx, &id).await?
    } else {
        loan
    };
    let steps = crate::accrual::accrue(&loan, rate, on, false)?;
    for step in &steps {
        write_accrual(tx, &id, step, false).await?;
    }
    let loan = if steps.is_empty() {
        loan
    } else {
        read_loan(tx, &id).await?
    };
    penalise(tx, &loan, rate.1, on).await?;
    settle_day(tx, &id, on, terms).await
}

impl LendingModule {
    async fn day_of(
        &self,
        ctx: &mut Context,
        id: &str,
        on: Date,
        terms: &Arc<Terms>,
    ) -> Result<bool, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.RunDayEnd",
            "loan",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.RunDayEnd"), |tx| {
            let (id, terms) = (id.to_owned(), Arc::clone(terms));
            Box::pin(async move {
                let borrower = read_loan(tx, &id).await?.borrower;
                tx.optional::<LockBorrower>((&borrower,)).await?;
                let loan = read_loan(tx, &id).await?;
                if !crate::quiet::waits(&loan, on)? {
                    return Ok::<_, Fault>(false);
                }
                day_work(tx, loan, on, &terms).await?;
                Ok(true)
            })
        })
        .await
    }

    /// Every loan that has not had this date, then the allowance. A loan that cannot be
    /// handled does not hold back the others; the run then fails and is run again.
    async fn day_end(&self, ctx: &mut Context, on: Date) -> Result<u32, Fault> {
        if on > self.today()? {
            return Err(Fault::invalid("businessDate"));
        }
        let terms = self.terms().await?;
        // Loans that a lender keeps arise no charge here.
        if terms.connected {
            return Ok(0);
        }
        let (mut after, mut loans, mut failed) = (String::new(), 0_u32, None);
        loop {
            let page = ctx
                .read_boxed(|rx| {
                    let (on, after) = (on.to_string(), after.clone());
                    Box::pin(async move {
                        Ok::<_, Fault>(rx.all::<DueLoans>((&on, &after, PAGE)).await?)
                    })
                })
                .await?;
            let Some((last,)) = page.last() else { break };
            after.clone_from(last);
            let page: Vec<String> = page.into_iter().map(|(id,)| id).collect();
            let (together, alone) = self.day_of_pages(ctx, &page, on, &terms).await;
            loans = loans.saturating_add(together);
            for id in &alone {
                match self.day_of(ctx, id, on, &terms).await {
                    Ok(true) => loans = loans.saturating_add(1),
                    Ok(false) => {}
                    Err(fault) => failed = Some(fault),
                }
            }
        }
        if let Some(fault) = failed {
            return Err(fault);
        }
        self.allow(ctx, on, &terms).await?;
        Ok(loans)
    }

    /// The day-end of a date for the job of the module. A date that is done already changes
    /// nothing.
    ///
    /// # Errors
    /// A date that has not come, and where a part or the database does not answer; the date
    /// is run again.
    pub async fn close_day(
        &self,
        ctx: &mut Context,
        on: CalendarDate,
    ) -> Result<u32, Refusal<LendingError>> {
        let on = date(&on.to_string()).map_err(refusal)?;
        self.day_end(ctx, on).await.map_err(refusal)
    }

    pub(crate) async fn run_day(
        &self,
        ctx: &mut Context,
        request: &RunDayEndRequest,
        once: &Once,
    ) -> Result<RunDayEndResponse, Fault> {
        let on = date(&request.business_date.to_string())?;
        let loans = self.day_end(ctx, on).await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.RunDayEnd",
            "keep",
            Moment::BeforeStoring,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("lending.RunDayEnd"), |tx| {
                let once = once.clone();
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok::<_, Fault>(first);
                    }
                    let answer = RunDayEndResponse { loans };
                    once.keep(tx, &answer).await?;
                    Ok(answer)
                })
            })
            .await?;
        Ok(answer)
    }
}
