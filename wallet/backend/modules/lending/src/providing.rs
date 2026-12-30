// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A repayment of a loan that a lender keeps (LND-069): reserved, sent once under the ID of
//! the movement, asked about until clear, booked only when accepted.

use kit_contract::Refusal;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::MovementId;

use crate::fault::{Fault, refusal};
use crate::ports::{Accepted, Paid};
use crate::queries::{
    AnswerProvider, InsertProvider, OpenProvider, ProviderReported, ReadProvider,
};
use crate::{LendingError, LendingModule};

const PAGE: i64 = 100;

impl LendingModule {
    async fn provider_state(
        &self,
        ctx: &mut Context,
        key: &str,
    ) -> Result<Option<(String, bool, String)>, Fault> {
        ctx.read_boxed(|rx| {
            let key = key.to_owned();
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReadProvider>((&key,)).await?) })
        })
        .await
    }

    /// Records what is to be sent before it is sent; whether the record is new.
    async fn reserve_at_lender(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<bool, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Lender",
            "reserved",
            Moment::BeforeSending,
        ));
        let found = self.outside.movements.reserved(movement).await;
        let Some(paid) = found.ok_or_else(Fault::down)? else {
            return Ok(false);
        };
        if paid.kind != Paid::Repayment || paid.amount.minor_units() <= 0 {
            return Err(Fault::invalid("movement"));
        }
        let loan = self.loan(ctx, paid.loan).await?;
        if paid.amount.currency().code() != loan.currency {
            return Err(Fault::invalid("amount"));
        }
        self.boundaries.step_boundary(Boundary::new(
            "lending.Lender",
            "record",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Lender"), |tx| {
            let (key, loan) = (movement.to_string(), loan.id.clone());
            let amount = paid.amount.minor_units();
            Box::pin(async move {
                let made = tx.run::<InsertProvider>((&key, &loan, amount)).await?;
                Ok::<_, Fault>(made == 1)
            })
        })
        .await
    }

    async fn ask_lender(&self, ctx: &mut Context, movement: MovementId) -> Result<(), Fault> {
        if !self.terms().await?.connected {
            return Err(LendingError::CapabilityMissing.into());
        }
        let key = movement.to_string();
        if self.provider_state(ctx, &key).await?.is_none() {
            self.reserve_at_lender(ctx, movement).await?;
        }
        let Some((state, reported, loan)) = self.provider_state(ctx, &key).await? else {
            return Ok(());
        };
        if reported {
            return Ok(());
        }
        let state = if state == "sending" {
            let Some(answer) = self.send_to_lender(ctx, movement).await? else {
                return Ok(());
            };
            answer
        } else {
            state
        };
        let captured = state == "accepted";
        if !captured {
            self.outside.signals.raise("lending.repaymentRefused", &key);
        }
        self.boundaries.step_boundary(Boundary::new(
            "lending.Lender",
            "report",
            Moment::BeforeSending,
        ));
        if captured {
            self.outdate(ctx, &loan).await?;
        }
        let told = self.outside.movements.report(movement, captured).await;
        told.ok_or_else(Fault::down)?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.Lender",
            "reported",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Lender"), |tx| {
            let key = key.clone();
            Box::pin(async move {
                tx.run::<ProviderReported>((&key,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Asks what became of it, and sends it only where the lender never had it. The stored
    /// state where the answer is clear; nothing where it is not.
    async fn send_to_lender(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<Option<String>, Fault> {
        let key = movement.to_string();
        let found = self.outside.movements.reserved(movement).await;
        let paid = found.ok_or_else(Fault::down)?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.Lender",
            "enquire",
            Moment::BeforeSending,
        ));
        let lender = &self.outside.lender;
        let mut answer = lender.repaid(&key).await;
        if let (Some(Accepted::Absent), Some(paid)) = (answer, paid) {
            let kept = self.kept(ctx, &paid.loan.to_string()).await?;
            let reference = kept.and_then(|kept| kept.reference);
            let reference = reference.ok_or(LendingError::ProviderUnavailable)?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Lender",
                "repay",
                Moment::BeforeSending,
            ));
            answer = lender.repay(&key, &reference, paid.amount).await;
        }
        let state = match answer {
            Some(Accepted::Yes) => "accepted",
            Some(Accepted::No) => "refused",
            // No answer is never a yes.
            Some(Accepted::Absent | Accepted::Pending) | None => return Ok(None),
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.Lender",
            "answer",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Lender"), |tx| {
            let key = key.clone();
            Box::pin(async move {
                tx.run::<AnswerProvider>((&key, state)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(Some(state.to_owned()))
    }

    /// On a `loan_repayment` that waits for its service step.
    ///
    /// # Errors
    /// Where a part or the database does not answer; it is asked again later.
    pub async fn follow_reserved(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), Refusal<LendingError>> {
        self.ask_lender(ctx, movement).await.map_err(refusal)
    }

    /// Goes on with every repayment at the lender that is not finished.
    pub(crate) async fn follow_lender(&self, ctx: &mut Context) -> Result<(), Fault> {
        let open = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenProvider>((PAGE,)).await?) })
            })
            .await?;
        for (movement,) in open {
            let movement = MovementId::parse(&movement).map_err(|_| Fault::Damaged)?;
            self.ask_lender(ctx, movement).await?;
        }
        Ok(())
    }
}
