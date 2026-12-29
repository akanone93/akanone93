// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.OpenOffer` and `lending.AcceptOffer` (LND-007, LND-018, LND-032..036).

use std::sync::Arc;

use kit_contract::{Admitted, Channel, Code};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{LoanId, PartyId};

use crate::access::{Borrower, Wish};
use crate::application::{changed, owns, saved};
use crate::decision::{Inputs, affordable, monthly_load};
use crate::exposure::hold;
use crate::fault::Fault;
use crate::offer::{Offer, date};
use crate::once::Once;
use crate::product::{APP, Product, Terms};
use crate::queries::{
    AcceptOffer, ContractSent, ExpireOffers, InsertCreation, InsertLoan, InsertSheet, LoanOf,
    LockBorrower, MarkOpened, ReadApplication, ReadDecision, ReadOffer, UnsentContracts, VoidOffer,
};
use crate::row::Row;
use crate::{
    AcceptOfferRequest, AcceptOfferResponse, LendingError, LendingLoanState, LendingModule,
    OpenOfferRequest, OpenOfferResponse, Reservation, op,
};

const PAGE: i64 = 100;

async fn latest(tx: &mut Tx<'_>, application: &str) -> Result<Offer, Fault> {
    let found = tx.optional::<ReadOffer>((application,)).await?;
    let (text, lapsed) = found.ok_or_else(changed)?;
    Offer::read(&text, lapsed)
}

/// The application of the caller as it stands, and its latest offer.
async fn mine(tx: &mut Tx<'_>, who: Borrower, id: &str) -> Result<(Row, Option<Offer>), Fault> {
    let found = tx.optional::<ReadApplication>((id,)).await?;
    let (text, lapsed) = found.ok_or_else(Fault::not_found)?;
    let row = Row::read(&text, lapsed)?;
    if !owns(who, &row) {
        return Err(Fault::not_found());
    }
    let offer = tx.optional::<ReadOffer>((id,)).await?;
    let offer = offer.map(|(text, lapsed)| Offer::read(&text, lapsed));
    Ok((row, offer.transpose()?))
}

/// The offer that can still be opened or accepted.
fn standing(row: &Row, offer: Option<Offer>) -> Result<Offer, Fault> {
    match (row.state.as_str(), offer) {
        ("offered", Some(offer)) if offer.lapsed => Err(LendingError::OfferExpired.into()),
        ("offered", Some(offer)) if offer.void => Err(LendingError::ConditionsChanged.into()),
        ("offered", Some(offer)) => Ok(offer),
        ("expired", Some(_)) => Err(LendingError::OfferExpired.into()),
        _ => Err(changed()),
    }
}

/// What an acceptance has to match, before anything else is asked.
fn matches_offer(request: &AcceptOfferRequest, row: &Row, offer: &Offer) -> Result<(), Fault> {
    let amount = request.amount;
    if request.contract_hash.to_string() != offer.contract_hash
        || amount.currency().code() != offer.currency
        || amount.minor_units() != offer.amount
        || row.currency != offer.currency
    {
        return Err(LendingError::ContractMismatch.into());
    }
    Ok(())
}

/// Everything an accepted loan is written from.
#[derive(Clone)]
struct Acceptance {
    row: Row,
    offer_version: u32,
    amount: i64,
    loan: LoanId,
    load: i64,
    product: Product,
    terms: Arc<Terms>,
    /// The approval of the contract, for a lender.
    approval: String,
}

/// One transaction: the offer, the application, the reservation under the lock of the
/// borrower, and the loan.
async fn book(
    tx: &mut Tx<'_>,
    made: &Acceptance,
    once: &Once,
) -> Result<AcceptOfferResponse, Fault> {
    if let Some(first) = once.first(tx).await? {
        return Ok(first);
    }
    tx.optional::<LockBorrower>((&made.row.borrower,)).await?;
    let id = &*made.row.id;
    // Another acceptance may have been first: both get the one loan (LND-035).
    if let Some((loan,)) = tx.optional::<LoanOf>((id,)).await? {
        let answer = accepted(LoanId::parse(&loan).map_err(|_| Fault::Damaged)?);
        once.keep(tx, &answer).await?;
        return Ok(answer);
    }
    let version = i32::try_from(made.offer_version).map_err(|_| Fault::Damaged)?;
    if tx.run::<AcceptOffer>((id, version)).await? != 1 {
        return Err(changed());
    }
    let mut row = made.row.clone();
    "accepted".clone_into(&mut row.state);
    saved(tx, &row).await?;
    let ask = Reservation {
        application: made.row.id()?,
        borrower: made.row.borrower()?,
        product: &made.product,
        wanted: made.amount,
        minimum: made.amount,
    };
    hold(tx, &made.terms, ask).await?;
    let loan = made.loan.to_string();
    if tx.run::<InsertLoan>((id, &loan, made.load)).await? != 1 {
        return Err(Fault::Damaged);
    }
    if made.terms.connected {
        tx.run::<InsertCreation>((&loan, &made.approval)).await?;
    }
    let answer = accepted(made.loan);
    once.keep(tx, &answer).await?;
    Ok(answer)
}

fn accepted(loan_id: LoanId) -> AcceptOfferResponse {
    AcceptOfferResponse {
        loan_id,
        state: LendingLoanState::Accepted,
    }
}

impl LendingModule {
    pub(crate) async fn open(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::OpenOffer>,
        request: &OpenOfferRequest,
    ) -> Result<OpenOfferResponse, Fault> {
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let who = Borrower::of(admitted.principal())?;
        self.check_right(who, Wish::Read).await?;
        let id = request.application_id.to_string();
        let (row, offer) = mine(tx, who, &id).await?;
        let offer = standing(&row, offer)?;
        let version = i32::try_from(offer.version).map_err(|_| Fault::Damaged)?;
        if admitted.principal().channel() == Channel::Ussd {
            self.within_ussd(offer.amount).await?;
            // The screen before the PIN is the opened fact sheet; it also follows in writing.
            tx.run::<InsertSheet>((&id, version, &offer.fact_sheet_ref))
                .await?;
        }
        tx.run::<MarkOpened>((&id, version)).await?;
        let answer = OpenOfferResponse {
            offer: latest(tx, &id).await?.shown()?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// `lending.ussdMaxAmount` (LND-140): zero is off.
    async fn within_ussd(&self, amount: i64) -> Result<(), Fault> {
        if amount <= self.terms().await?.ussd_max_amount {
            return Ok(());
        }
        let app = Code::parse(APP).map_err(|_| Fault::Damaged)?;
        Err(LendingError::ChannelNotAllowed {
            channels: vec![app],
        }
        .into())
    }

    /// Whether what counted for the offer still holds (LND-035).
    async fn still_holds(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AcceptOffer>,
        who: Borrower,
        row: &Row,
        offer: &Offer,
    ) -> Result<Option<Acceptance>, Fault> {
        let terms = self.terms().await?;
        let current = terms.current(&row.product_code);
        let Some(product) = current.filter(|p| p.version == row.product_version) else {
            return Ok(None);
        };
        let way = self.way(admitted.principal()).await?;
        if !way.offers(&terms, product) || self.obstacle(who, product, &terms).await?.is_some() {
            return Ok(None);
        }
        let target = row.payout_target.as_deref().ok_or(Fault::Damaged)?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.AcceptOffer",
            "target",
            Moment::BeforeSending,
        ));
        let parties = &self.outside.parties;
        match parties.owns_target(row.borrower()?, target).await {
            Some(true) => {}
            Some(false) => return Ok(None),
            None => return Err(Fault::down()),
        }
        let (own, _) = self.owed(ctx, row, product).await?;
        let Some(mut inputs) = self.decided_on(ctx, &row.id).await? else {
            return Ok(None);
        };
        // The instalments of loans taken meanwhile count as well (LND-022).
        inputs.own_instalments = own;
        inputs.asked = offer.amount;
        inputs.free = offer.amount;
        if affordable(&inputs, product).is_none_or(|fits| fits < offer.amount) {
            return Ok(None);
        }
        let payout = date(&offer.planned_payout)?;
        let approval = admitted.evidence().approval();
        let load = monthly_load(
            product,
            offer.amount,
            offer.term,
            payout,
            offer.first_due_days,
        );
        Ok(Some(Acceptance {
            row: row.clone(),
            offer_version: offer.version,
            amount: offer.amount,
            loan: LoanId::new(&*self.outside.clock, &*self.outside.random),
            load: load.ok_or(Fault::Damaged)?,
            product: product.clone(),
            terms,
            approval: approval.map_or_else(String::new, |approval| approval.id().to_string()),
        }))
    }

    async fn decided_on(&self, ctx: &mut Context, id: &str) -> Result<Option<Inputs>, Fault> {
        let id = id.to_owned();
        let found = ctx
            .read_boxed(|rx| {
                let id = id.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReadDecision>((&id,)).await?) })
            })
            .await?;
        found
            .map(|(text, _)| serde_json::from_str(&text).map_err(|_| Fault::Damaged))
            .transpose()
    }

    /// Ends the lapsed offers; `only` names one application, or is empty for a page of all.
    pub(crate) async fn expire_offers(&self, ctx: &mut Context, only: &str) -> Result<(), Fault> {
        let only = only.to_owned();
        self.boundaries.step_boundary(Boundary::new(
            "lending.Upkeep",
            "expire_offers",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("lending.ExpireOffers"), |tx| {
            let only = only.clone();
            Box::pin(async move {
                tx.all::<ExpireOffers>((&only, PAGE)).await?;
                Ok(())
            })
        })
        .await
    }

    async fn void(&self, ctx: &mut Context, row: &Row, version: u32) -> Result<(), Fault> {
        let version = i32::try_from(version).map_err(|_| Fault::Damaged)?;
        let id = row.id.clone();
        self.boundaries.step_boundary(Boundary::new(
            "lending.AcceptOffer",
            "void",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("lending.AcceptOffer"), |tx| {
            let id = id.clone();
            Box::pin(async move {
                tx.run::<VoidOffer>((&id, version)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn accept(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AcceptOffer>,
        request: &AcceptOfferRequest,
        once: &Once,
    ) -> Result<AcceptOfferResponse, Fault> {
        let who = Borrower::of(admitted.principal())?;
        self.check_right(who, Wish::Change).await?;
        if request
            .acting_for
            .is_some_and(|p: PartyId| Some(p) != who.acting_for)
        {
            return Err(Fault::invalid("actingFor"));
        }
        let id = request.application_id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "lending.AcceptOffer",
            "read",
            Moment::BeforeChange,
        ));
        let (row, offer, loan) = ctx
            .transaction_boxed(Cause::operation("lending.ReadOffer"), |tx| {
                let id = id.clone();
                Box::pin(async move {
                    let (row, offer) = mine(tx, who, &id).await?;
                    let loan = tx.optional::<LoanOf>((&id,)).await?;
                    Ok::<_, Fault>((row, offer, loan))
                })
            })
            .await?;
        if let (Some((loan,)), Some(offer)) = (loan, &offer) {
            matches_offer(request, &row, offer)?;
            let loan = LoanId::parse(&loan).map_err(|_| Fault::Damaged)?;
            return self.keep_answer(ctx, once, accepted(loan)).await;
        }
        let offer = match standing(&row, offer) {
            Err(fault) => {
                self.expire_offers(ctx, &id).await?;
                return Err(fault);
            }
            Ok(offer) => offer,
        };
        matches_offer(request, &row, &offer)?;
        if offer.opened_at.is_none() {
            return Err(LendingError::OfferNotOpened.into());
        }
        if admitted.principal().channel() == Channel::Ussd {
            self.within_ussd(offer.amount).await?;
        }
        self.guaranteed(ctx, &id, offer.needs_guarantor).await?;
        let Some(made) = self.still_holds(ctx, admitted, who, &row, &offer).await? else {
            self.void(ctx, &row, offer.version).await?;
            return Err(LendingError::ConditionsChanged.into());
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.AcceptOffer",
            "book",
            Moment::BeforeChange,
        ));
        let made = Arc::new(made);
        let answer = ctx
            .transaction_boxed(Cause::operation("lending.AcceptOffer"), |tx| {
                let (made, once) = (Arc::clone(&made), once.clone());
                Box::pin(async move { book(tx, &made, &once).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.AcceptOffer",
            "answer",
            Moment::AfterChange,
        ));
        Ok(answer)
    }

    async fn keep_answer(
        &self,
        ctx: &mut Context,
        once: &Once,
        answer: AcceptOfferResponse,
    ) -> Result<AcceptOfferResponse, Fault> {
        let loan = answer.loan_id;
        self.boundaries.step_boundary(Boundary::new(
            "lending.AcceptOffer",
            "keep",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.AcceptOffer"), |tx| {
            let once = once.clone();
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok::<_, Fault>(first);
                }
                let answer = accepted(loan);
                once.keep(tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    /// Puts each contract that is still owed into the inbox of its borrower (LND-036).
    pub(crate) async fn send_contracts(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<UnsentContracts>((PAGE,)).await?) })
            })
            .await?;
        for (loan, borrower, contract) in waiting {
            let borrower = PartyId::parse(&borrower).map_err(|_| Fault::Damaged)?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "contract",
                Moment::BeforeSending,
            ));
            if self.outside.documents.deliver(borrower, &contract).await {
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Upkeep",
                    "contract_sent",
                    Moment::BeforeStoring,
                ));
                ctx.transaction_boxed(Cause::operation("lending.Contract"), |tx| {
                    let loan = loan.clone();
                    Box::pin(async move {
                        tx.run::<ContractSent>((&loan,)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        Ok(())
    }
}
