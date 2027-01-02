// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What goes on without a request: applications whose time has passed, and messages that are
//! still to be sent (LND-016).

use kit_contract::Refusal;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment, Round};
use kit_ids::{ApplicationId, LoanId, PartyId};

use crate::fault::{Fault, refusal};
use crate::queries::{
    NoticeSent, OpenNotices, OpenRemovals, OpenSheets, RemovalSent, SheetSent, SweepExpired,
};
use crate::{LendingError, LendingModule};

/// How many are handled in one call.
const PAGE: i64 = 100;

impl LendingModule {
    /// Ends the applications whose lifetime has passed and sends the messages that wait. It
    /// may run again at any time; a page of each is handled.
    ///
    /// # Errors
    /// Where the database does not answer.
    pub async fn tidy(&self, ctx: &mut Context) -> Result<(), Refusal<LendingError>> {
        let mut round = Round::new();
        round.note(self.expire(ctx).await.map_err(refusal));
        round.note(self.expire_offers(ctx, "").await.map_err(refusal));
        round.note(self.decide_waiting(ctx).await.map_err(refusal));
        round.note(self.send_contracts(ctx).await.map_err(refusal));
        round.note(self.inform_guarantors(ctx).await.map_err(refusal));
        round.note(self.tell_guarantors(ctx).await.map_err(refusal));
        round.note(self.send_sheets(ctx).await.map_err(refusal));
        round.note(self.report_records(ctx).await.map_err(refusal));
        round.note(self.follow_payouts(ctx).await.map_err(refusal));
        round.note(self.return_excess(ctx).await.map_err(refusal));
        round.note(self.end_mandates(ctx).await.map_err(refusal));
        round.note(self.post_charges(ctx).await.map_err(refusal));
        round.note(self.refund(ctx).await.map_err(refusal));
        round.note(self.remove_records(ctx).await.map_err(refusal));
        round.note(self.lapse_notices(ctx).await.map_err(refusal));
        round.note(self.lapse_help(ctx).await.map_err(refusal));
        round.note(self.post_allowance(ctx).await.map_err(refusal));
        round.note(self.send_reminders(ctx).await.map_err(refusal));
        round.note(self.send_notices(ctx, "").await.map_err(refusal));
        round.note(self.follow_lender(ctx).await.map_err(refusal));
        round.end()
    }

    async fn expire(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Upkeep",
            "expire",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Expire"), |tx| {
            Box::pin(async move {
                tx.all::<SweepExpired>((PAGE,)).await?;
                Ok(())
            })
        })
        .await
    }

    /// Asks the bureau to take away the record of a loan confirmed as fraud (LND-094), until
    /// it has answered.
    async fn remove_records(&self, ctx: &mut Context) -> Result<(), Fault> {
        let open = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenRemovals>((PAGE,)).await?) })
            })
            .await?;
        for (loan, borrower, content) in open {
            let id = LoanId::parse(&loan).map_err(|_| Fault::Damaged)?;
            let borrower = PartyId::parse(&borrower).map_err(|_| Fault::Damaged)?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "removal",
                Moment::BeforeSending,
            ));
            if self
                .outside
                .bureau
                .remove_record(id, borrower, &content)
                .await
                .is_none()
            {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "removed",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(Cause::operation("lending.Removal"), |tx| {
                let loan = loan.clone();
                Box::pin(async move {
                    tx.run::<RemovalSent>((&loan,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// The fact sheets of offers seen on USSD go to the inbox and by SMS (LND-140).
    async fn send_sheets(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenSheets>((PAGE,)).await?) })
            })
            .await?;
        for (application, version, borrower, sheet) in waiting {
            let borrower = PartyId::parse(&borrower).map_err(|_| Fault::Damaged)?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "sheet",
                Moment::BeforeSending,
            ));
            let documents = &self.outside.documents;
            if !documents.deliver(borrower, &sheet).await || !documents.text(borrower, &sheet).await
            {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "sheet_sent",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(Cause::operation("lending.Sheet"), |tx| {
                let application = application.clone();
                Box::pin(async move {
                    tx.run::<SheetSent>((&application, version)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// One message for each time documents are waited for. A message that is not taken stays
    /// and is offered again with the same number, so the receiver can tell a repeat.
    pub(crate) async fn send_notices(&self, ctx: &mut Context, only: &str) -> Result<(), Fault> {
        let only = only.to_owned();
        let waiting = ctx
            .read_boxed(|rx| {
                let only = only.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenNotices>((&only, PAGE)).await?) })
            })
            .await?;
        for (application, version, borrower, documents) in waiting {
            let id = ApplicationId::parse(&application).map_err(|_| Fault::Damaged)?;
            let borrower = PartyId::parse(&borrower).map_err(|_| Fault::Damaged)?;
            let documents: Vec<String> =
                serde_json::from_str(&documents).map_err(|_| Fault::Damaged)?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "notice",
                Moment::BeforeSending,
            ));
            let notices = &self.outside.notices;
            if notices
                .documents_missing(id, borrower, version, &documents)
                .await
            {
                self.mark_sent(ctx, &application, version).await?;
            }
        }
        Ok(())
    }

    async fn mark_sent(&self, ctx: &mut Context, id: &str, version: i32) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Upkeep",
            "sent",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Notice"), |tx| {
            let id = id.to_owned();
            Box::pin(async move {
                tx.run::<NoticeSent>((&id, version)).await?;
                Ok(())
            })
        })
        .await
    }
}
