// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A merchant advance: repaid from each paid batch (LND-102), and all of it due after the
//! longest time of the product (LND-103).

use jiff::civil::Date;
use kit_contract::Refusal;
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{LoanId, PartyId};
use kit_money::Money;

use crate::fault::{Fault, refusal};
use crate::loan::Loan;
use crate::offer::{Line, date};
use crate::ports::{Known, Moved, Payment};
use crate::product::Product;
use crate::queries::{
    AutoLoansOf, BatchDebit, EndBatchDebit, InsertBatchDebit, InsertReschedule, LockBorrower,
};
use crate::{LendingError, LendingModule, LendingProductKind};

/// After the longest time of an advance, what was to fall later falls due in one row on that
/// day; the arrears rules take it from there.
pub(crate) async fn fall_due(
    tx: &mut Tx<'_>,
    loan: &Loan,
    product: &Product,
    on: Date,
) -> Result<bool, Fault> {
    if product.kind != LendingProductKind::MerchantAdvance {
        return Ok(false);
    }
    let start = date(loan.disbursed_on.as_deref().ok_or(Fault::Damaged)?)?;
    let days = jiff::Span::new().days(i64::from(product.advance_max_days));
    let limit = start.checked_add(days).map_err(|_| Fault::Damaged)?;
    if on < limit {
        return Ok(false);
    }
    let mut rows: Vec<Line> = Vec::new();
    let mut rest: Option<Line> = None;
    for line in &loan.schedule {
        if date(&line.due)? <= limit && date(&line.pay)? <= limit {
            rows.push(line.clone());
            continue;
        }
        let all = rest.get_or_insert_with(|| Line {
            principal: 0,
            interest: 0,
            fees: 0,
            due: limit.to_string(),
            pay: limit.to_string(),
            outstanding: 0,
            ..line.clone()
        });
        all.principal = all.principal.saturating_add(line.principal);
        all.interest = all.interest.saturating_add(line.interest);
        all.fees = all.fees.saturating_add(line.fees);
    }
    let Some(rest) = rest else { return Ok(false) };
    rows.push(rest);
    let rows = serde_json::to_string(&rows).map_err(|_| Fault::Damaged)?;
    tx.run::<InsertReschedule>((&loan.id, "advance_due", &rows))
        .await?;
    Ok(true)
}

impl LendingModule {
    /// Writes the share of the batch for one loan, once; what is to be sent for it.
    async fn share_of(
        &self,
        ctx: &mut Context,
        id: &str,
        batch: &str,
        paid: Money,
    ) -> Result<Option<i64>, Fault> {
        let held = LoanId::parse(id).map_err(|_| Fault::Damaged)?;
        let loan = self.loan(ctx, held).await?;
        let (_, _, product) = self.rate(&loan).await?;
        if product.kind != LendingProductKind::MerchantAdvance
            || paid.currency().code() != loan.currency
        {
            return Ok(None);
        }
        let share = paid.percentage(product.advance_share);
        let share = share.map_err(|_| Fault::Damaged)?.minor_units();
        self.boundaries.step_boundary(Boundary::new(
            "lending.Batch",
            "share",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Batch"), |tx| {
            let (id, batch) = (id.to_owned(), batch.to_owned());
            let borrower = loan.borrower.clone();
            Box::pin(async move {
                tx.optional::<LockBorrower>((&borrower,)).await?;
                if let Some((amount, state)) = tx.optional::<BatchDebit>((&id, &batch)).await? {
                    return Ok::<_, Fault>((state == "sent").then_some(amount));
                }
                let made = tx
                    .optional::<InsertBatchDebit>((&id, &batch, share))
                    .await?;
                Ok(made.map(|(amount,)| amount))
            })
        })
        .await
    }

    async fn take_share(
        &self,
        ctx: &mut Context,
        id: &str,
        batch: &str,
        amount: i64,
    ) -> Result<(), Fault> {
        let loan = LoanId::parse(id).map_err(|_| Fault::Damaged)?;
        let loan = self.loan(ctx, loan).await?;
        let key = format!("{id}:batch:{batch}");
        self.boundaries.step_boundary(Boundary::new(
            "lending.Batch",
            "enquire",
            Moment::BeforeSending,
        ));
        let movements = &self.outside.movements;
        let moved = match movements.enquire(&key).await {
            Some(Known::Is(moved)) => Some(moved),
            Some(Known::Absent) => {
                // A permission that was ended since gives no debit.
                let (Some(source), true) = (loan.auto_source.clone(), loan.auto_state == "on")
                else {
                    return self.end_share(ctx, id, batch, "failed").await;
                };
                let payment = Payment {
                    key: key.clone(),
                    kind: "loan_repayment",
                    loan: loan.id()?,
                    borrower: loan.borrower()?,
                    account: source,
                    amount: loan.money(amount)?,
                    fee: loan.money(0)?,
                    floor: loan.money(0)?,
                    mandate: loan.mandate_ref.clone(),
                };
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Batch",
                    "submit",
                    Moment::BeforeSending,
                ));
                movements.submit(payment).await
            }
            None => None,
        };
        match moved {
            Some(Moved::Completed { movement, .. }) => {
                // Booked before the share is released, so that no later batch takes too much.
                let booked = self.follow_repayment(ctx, movement).await;
                booked.map_err(|_| Fault::down())?;
                self.end_share(ctx, id, batch, "done").await
            }
            Some(Moved::Ended(_)) => self.end_share(ctx, id, batch, "failed").await,
            Some(Moved::Pending) | None => Err(Fault::down()),
        }
    }

    async fn end_share(
        &self,
        ctx: &mut Context,
        id: &str,
        batch: &str,
        state: &'static str,
    ) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new("lending.Batch", "end", Moment::BeforeStoring));
        ctx.transaction_boxed(Cause::operation("lending.Batch"), |tx| {
            let (id, batch) = (id.to_owned(), batch.to_owned());
            Box::pin(async move {
                tx.run::<EndBatchDebit>((&id, &batch, state)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn batch(&self, ctx: &mut Context, batch: &str) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Batch",
            "read",
            Moment::BeforeSending,
        ));
        let found = self.outside.movements.batch(batch).await;
        let Some((merchant, paid)) = found.ok_or_else(Fault::down)? else {
            return Ok(());
        };
        let loans = ctx
            .read_boxed(|rx| {
                let merchant: PartyId = merchant;
                Box::pin(async move {
                    let merchant = merchant.to_string();
                    Ok::<_, Fault>(rx.all::<AutoLoansOf>((&merchant,)).await?)
                })
            })
            .await?;
        for (id,) in loans {
            if let Some(amount) = self.share_of(ctx, &id, batch, paid).await? {
                self.take_share(ctx, &id, batch, amount).await?;
            }
        }
        Ok(())
    }

    /// On `settlement.batchPaid`. The event only names the batch; what was paid is asked.
    ///
    /// # Errors
    /// Where a part or the database does not answer; it is asked again later.
    pub async fn follow_batch(
        &self,
        ctx: &mut Context,
        batch: &str,
    ) -> Result<(), Refusal<LendingError>> {
        self.batch(ctx, batch).await.map_err(refusal)
    }
}
