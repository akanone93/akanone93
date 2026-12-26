// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.AnswerGuarantee` and what a guarantor is told (LND-104, LND-105).

use kit_contract::{Admitted, Code};
use kit_db::{Cause, Context, Tx};
use kit_events::write;
use kit_flow::{Boundary, Moment};
use kit_ids::{LoanId, PartyId};

use crate::application::changed;
use crate::fault::Fault;
use crate::guarantee::{Held, guarantor, held};
use crate::once::Once;
use crate::payout::{End, finish};
use crate::queries::{
    AnswerInvitation, EndOffered, GuaranteeNoticeSent, GuaranteeNotices, Informed, LiveGuarantee,
    LockBorrower, LockLoanOf, StartPayout, Uninformed, VoidOffer,
};
use crate::{
    AnswerGuaranteeRequest, AnswerGuaranteeResponse, LendingError, LendingEvent,
    LendingGuarantorNotice, LendingModule, op,
};

const PAGE: i64 = 100;

async fn accept(
    tx: &mut Tx<'_>,
    id: &str,
    person: PartyId,
    eligible: bool,
    shown: Option<&str>,
) -> Result<(), Fault> {
    let found: Held = held(tx, id).await?;
    let same = shown == Some(&*found.view_hash);
    let own = found.guarantor.as_deref() == Some(&*person.to_string());
    if found.state == "accepted" && own && same {
        return Ok(());
    }
    if !eligible || !own {
        return Err(LendingError::GuarantorNotEligible.into());
    }
    if found.state != "invited" {
        return Err(changed());
    }
    if !same {
        return Err(LendingError::ContractMismatch.into());
    }
    if !found.ready {
        return Err(LendingError::OfferNotOpened.into());
    }
    if tx.run::<AnswerInvitation>((id, "accepted")).await? != 1 {
        return Err(changed());
    }
    Ok(())
}

/// Declines an invitation, or withdraws an acceptance as long as the payout is not submitted;
/// the offer then ends. The locks are taken in the order of acceptance and payout.
async fn step_back(tx: &mut Tx<'_>, id: &str) -> Result<(), Fault> {
    let found = held(tx, id).await?;
    if found.state == "invited" {
        tx.run::<AnswerInvitation>((id, "declined")).await?;
        return Ok(());
    }
    tx.optional::<LockBorrower>((&found.borrower,)).await?;
    let application = &*found.application_id;
    let loan = tx.optional::<LockLoanOf>((application,)).await?;
    // Read again under the locks: it may have been released meanwhile.
    if held(tx, id).await?.state != "accepted" {
        return Err(changed());
    }
    match loan {
        None => {
            let version = i32::try_from(found.offer_version).map_err(|_| Fault::Damaged)?;
            tx.run::<VoidOffer>((application, version)).await?;
            tx.run::<EndOffered>((application,)).await?;
        }
        Some((loan, state)) if state == "accepted" => {
            // Nothing was sent: the loan goes the way of a payout that failed.
            tx.run::<StartPayout>((&loan,)).await?;
            finish(tx, &loan, &End::Failed("guarantor_withdrew")).await?;
        }
        Some(_) => return Err(changed()),
    }
    Ok(())
}

impl LendingModule {
    pub(crate) async fn answer_invitation(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerGuarantee>,
        request: &AnswerGuaranteeRequest,
    ) -> Result<AnswerGuaranteeResponse, Fault> {
        let principal = admitted.principal();
        let person = guarantor(principal)?;
        let kept = self.outside.codes.keeps(request.code.as_str());
        let mut hidden = request.clone();
        hidden.code = kit_contract::Token::parse(&kept).map_err(|_| Fault::Damaged)?;
        let answer = self
            .once(ctx, admitted, &hidden, async |ctx, once| {
                let eligible = self.eligible(person).await?;
                let id = self.open_code(ctx, principal, &kept, eligible).await?;
                self.settle_answer(ctx, &id, (person, eligible), request, once)
                    .await
            })
            .await?;
        if answer.accepted {
            // Told before the borrower can accept the offer (LND-105); the upkeep tries again.
            self.inform_guarantors(ctx).await?;
        }
        Ok(answer)
    }

    async fn settle_answer(
        &self,
        ctx: &mut Context,
        id: &str,
        who: (PartyId, bool),
        request: &AnswerGuaranteeRequest,
        once: &Once,
    ) -> Result<AnswerGuaranteeResponse, Fault> {
        let accepted = request.accept;
        let shown = request.version_hash.as_ref().map(ToString::to_string);
        self.boundaries.step_boundary(Boundary::new(
            "lending.AnswerGuarantee",
            "answer",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("lending.AnswerGuarantee"), |tx| {
                let (id, shown, once) = (id.to_owned(), shown.clone(), once.clone());
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok::<_, Fault>(first);
                    }
                    if accepted {
                        accept(tx, &id, who.0, who.1, shown.as_deref()).await?;
                    } else {
                        step_back(tx, &id).await?;
                    }
                    let answer = AnswerGuaranteeResponse { accepted };
                    once.keep(tx, &answer).await?;
                    Ok(answer)
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.AnswerGuarantee",
            "answered",
            Moment::AfterChange,
        ));
        Ok(answer)
    }

    /// Puts the guarantee into the inbox of each accepted guarantor not yet informed.
    pub(crate) async fn inform_guarantors(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Uninformed>((PAGE,)).await?) })
            })
            .await?;
        for (id, party, document) in waiting {
            self.inform(ctx, &id, &party, &document).await?;
        }
        Ok(())
    }

    async fn inform(
        &self,
        ctx: &mut Context,
        id: &str,
        party: &str,
        document: &str,
    ) -> Result<(), Fault> {
        let party = PartyId::parse(party).map_err(|_| Fault::Damaged)?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.Guarantee",
            "inform",
            Moment::BeforeSending,
        ));
        if !self.outside.documents.deliver(party, document).await {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "lending.Guarantee",
            "informed",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Guarantee"), |tx| {
            let id = id.to_owned();
            Box::pin(async move {
                tx.run::<Informed>((&id,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// What has to hold for the guarantor before the borrower accepts: there is one where the
    /// offer needs one, still eligible, and informed.
    pub(crate) async fn guaranteed(
        &self,
        ctx: &mut Context,
        application: &str,
        needed: bool,
    ) -> Result<(), Fault> {
        let live = ctx
            .read_boxed(|rx| {
                let id = application.to_owned();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<LiveGuarantee>((&id,)).await?) })
            })
            .await?;
        let Some((id, _, party, informed, document)) = live.filter(|l| l.1 == "accepted") else {
            return if needed {
                Err(LendingError::GuarantorNotEligible.into())
            } else {
                Ok(())
            };
        };
        let person = PartyId::parse(&party).map_err(|_| Fault::Damaged)?;
        if !self.eligible(person).await? {
            return Err(LendingError::GuarantorNotEligible.into());
        }
        if !informed {
            self.inform(ctx, &id, &party, &document).await?;
        }
        Ok(())
    }

    /// Publishes each notice that waits for a guarantor, once.
    pub(crate) async fn tell_guarantors(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<GuaranteeNotices>((PAGE,)).await?) })
            })
            .await?;
        for (id, loan, party, code) in waiting {
            let notice = LendingGuarantorNotice {
                loan_id: LoanId::parse(&loan).map_err(|_| Fault::Damaged)?,
                guarantor_party_id: PartyId::parse(&party).map_err(|_| Fault::Damaged)?,
                notice_code: Code::parse(&code).map_err(|_| Fault::Damaged)?,
            };
            let event = LendingEvent::GuarantorNotice(notice);
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "guarantor_notice",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(Cause::operation("lending.GuarantorNotice"), |tx| {
                let (id, loan, event) = (id.clone(), loan.clone(), event.clone());
                Box::pin(async move {
                    if tx.run::<GuaranteeNoticeSent>((&id,)).await? == 1 {
                        write(tx, &loan, &event).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}
