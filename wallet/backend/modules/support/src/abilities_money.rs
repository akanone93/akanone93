// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The two payments that staff sign together (ADR W-0022): each within the limit of the role of
//! both, recorded before the owner of the money is asked.

use kit_contract::{Admitted, Code, Halt, Wire};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ComplaintId, DisputeId};
use kit_money::Money;

use crate::abilities::{Signers, halted};
use crate::compensation::Compensation;
use crate::dispute_row::dispute_row;
use crate::fault::Fault;
use crate::module::SupportModule;
use crate::once::Once;
use crate::ports::Ports;
use crate::{
    BookProvisionalCreditRequest, BookProvisionalCreditResponse, CompensateRequest,
    CompensateResponse, SupportError, op,
};

fn paid(outcome: Compensation) -> Result<(Code, Option<kit_ids::MovementId>), Fault> {
    let (word, movement) = match outcome {
        Compensation::Paid(movement) => ("paid", Some(movement)),
        Compensation::Waiting => ("waiting", None),
        Compensation::Refused => ("refused", None),
    };
    let word = Code::parse(word).map_err(|_| Fault::Damaged("state"))?;
    Ok((word, movement))
}

impl<P: Ports> SupportModule<P> {
    /// The amount stands within the limit of the role of every signer.
    async fn within_role(
        &self,
        signers: &Signers,
        ability: &'static str,
        amount: Money,
    ) -> Result<(), Fault> {
        for staff in [signers.staff, signers.two()?] {
            let limit = self.ports.role_limit(staff, ability).await;
            let limit = limit.ok_or_else(Fault::unanswered)?;
            if limit.currency() != amount.currency() || amount.minor_units() > limit.minor_units() {
                return Err(Fault::General(GeneralError::NotAllowed));
            }
        }
        Ok(())
    }

    /// The stored answer of this key, or the record of the signed act before the owner of the
    /// money is asked.
    async fn sign_credit<A: Wire>(
        &self,
        ctx: &mut Context,
        signers: &Signers,
        (once, row): (&Once, RowId),
        (id, amount): (DisputeId, Money),
    ) -> Result<Option<A>, Fault> {
        self.within_role(signers, "book_credit", amount).await?;
        self.boundaries.step_boundary(Boundary::new(
            "support.BookProvisionalCredit",
            "sign_credit 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("support.BookProvisionalCredit"), |tx| {
            Box::pin(async move {
                let party = self.dispute_parties(tx, signers, id).await?;
                if let Some(first) = once.first(&self.keys, tx).await? {
                    return Ok(Some(first));
                }
                let subject = (dispute_row(id), party);
                self.record_as(tx, row, "book_credit", signers, subject)
                    .await?;
                Ok::<_, Fault>(None)
            })
        })
        .await
    }

    async fn sign_compensation<A: Wire>(
        &self,
        ctx: &mut Context,
        signers: &Signers,
        (once, act): (&Once, RowId),
        (id, amount): (ComplaintId, Money),
    ) -> Result<Option<A>, Fault> {
        self.within_role(signers, "compensate", amount).await?;
        self.boundaries.step_boundary(Boundary::new(
            "support.Compensate",
            "sign_compensation 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("support.Compensate"), |tx| {
            Box::pin(async move {
                let row = self.workable(tx, signers, id).await?;
                if let Some(first) = once.first(&self.keys, tx).await? {
                    return Ok(Some(first));
                }
                let subject = (row.id, row.party);
                self.record_as(tx, act, "compensate", signers, subject)
                    .await?;
                Ok::<_, Fault>(None)
            })
        })
        .await
    }

    /// Keeps the answer of a signed payment; a repeat that was faster has its own kept.
    async fn answered_once<A: Wire + Clone + Send + Sync>(
        &self,
        ctx: &mut Context,
        (operation, once): (&'static str, &Once),
        answer: A,
    ) -> Result<A, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            operation,
            "answered_once 1",
            Moment::BeforeStoring,
        ));
        let answer = &answer;
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move {
                if let Some(first) = once.first(&self.keys, tx).await? {
                    return Ok(first);
                }
                once.keep(&self.keys, tx, answer).await?;
                Ok::<_, Fault>(answer.clone())
            })
        })
        .await
    }

    pub(crate) async fn book_credit_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::BookProvisionalCredit>,
        request: BookProvisionalCreditRequest,
    ) -> Result<BookProvisionalCreditResponse, Halt<SupportError>> {
        let signers = Signers::of(admitted).map_err(halted)?;
        let once = Once::of(&self.keys, admitted, &request, 0).map_err(halted)?;
        let act = self.act_row(admitted, &request).map_err(halted)?;
        let (id, amount) = (request.dispute_id, request.amount);
        let first = self.sign_credit(ctx, &signers, (&once, act), (id, amount));
        if let Some(first) = first.await.map_err(halted)? {
            return Ok(first);
        }
        let asked = self.provisional_credit(ctx, id, signers.staff, amount);
        let (state, movement_id) = paid(asked.await?).map_err(halted)?;
        let answer = BookProvisionalCreditResponse { state, movement_id };
        let done = ("support.BookProvisionalCredit", &once);
        self.answered_once(ctx, done, answer).await.map_err(halted)
    }

    pub(crate) async fn compensate_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Compensate>,
        request: CompensateRequest,
    ) -> Result<CompensateResponse, Halt<SupportError>> {
        let signers = Signers::of(admitted).map_err(halted)?;
        let once = Once::of(&self.keys, admitted, &request, 0).map_err(halted)?;
        let act = self.act_row(admitted, &request).map_err(halted)?;
        let (id, amount) = (request.complaint_id, request.amount);
        let first = self.sign_compensation(ctx, &signers, (&once, act), (id, amount));
        if let Some(first) = first.await.map_err(halted)? {
            return Ok(first);
        }
        let asked = self.compensate(ctx, id, signers.staff, amount);
        let (state, movement_id) = paid(asked.await?).map_err(halted)?;
        let answer = CompensateResponse { state, movement_id };
        let done = ("support.Compensate", &once);
        self.answered_once(ctx, done, answer).await.map_err(halted)
    }
}
