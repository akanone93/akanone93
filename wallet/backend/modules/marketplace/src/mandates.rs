// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Mandates (`MKT-050` to `MKT-052`). The customer approves the terms; the database holds every
//! charge against them, and the engine moves the money.

use kit_contract::{Admitted, Approved, Declared};
use kit_db::{Cause, Context, DbError, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, Instant, MandateId, MovementId, PartnerId, PartyId, ShopId};
use kit_money::{Currency, Money};

use crate::module::{is_staff, read_answer, session_party};
use crate::once::Once;
use crate::queries::{
    EndMandateOf, FinishCharge, InsertMandate, LockMandate, MandateOf, NumberPayer, TakeCharge,
};
use crate::server::letters;
use crate::{
    ApproveMandateRequest, ApproveMandateResponse, ChargeAsk, ChargeMandateRequest,
    ChargeMandateResponse, EndMandateRequest, EndMandateResponse, Fault, MandateAsk, MarketError,
    MarketEvent, MarketMandateChanged, MarketMandateState, MarketModule, MarketPeriod, Sent, op,
};

/// A mandate as it stands, with where its charges go.
struct Terms {
    party: PartyId,
    partner: String,
    approval: ApprovalId,
    max_per_charge: Money,
    max_per_period: Money,
    period: MarketPeriod,
    running: bool,
    valid_to: Instant,
    shop: ShopId,
    fee_code: String,
}

async fn changed(
    tx: &mut Tx<'_>,
    mandate: &str,
    party: PartyId,
    partner: &str,
    state: MarketMandateState,
) -> Result<(), Fault> {
    let event = MarketEvent::MandateChanged(MarketMandateChanged {
        party_id: party,
        partner_id: PartnerId::parse(partner).map_err(|_| Fault::Damaged("partner"))?,
        state,
    });
    kit_events::write(tx, mandate, &event).await?;
    Ok(())
}

impl MarketModule {
    async fn terms(&self, ctx: &mut Context, id: &str) -> Result<Option<Terms>, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<MandateOf>((id,)).await }))
            .await?;
        let Some(row) = row else { return Ok(None) };
        let (party, partner, approval, currency, charge, sum, period, running, to, shop, fee) = row;
        let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
        let damaged = || Fault::Damaged("mandate");
        Ok(Some(Terms {
            party: PartyId::parse(&party).map_err(|_| damaged())?,
            partner,
            approval: ApprovalId::parse(&approval).map_err(|_| damaged())?,
            max_per_charge: Money::new(currency, charge),
            max_per_period: Money::new(currency, sum),
            period: MarketPeriod::of(&period).ok_or_else(damaged)?,
            running,
            valid_to: Instant::parse(&to).map_err(|_| damaged())?,
            shop: ShopId::parse(&shop.ok_or_else(damaged)?).map_err(|_| damaged())?,
            fee_code: fee.ok_or_else(damaged)?,
        }))
    }

    pub(crate) async fn approve_terms(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApproveMandate>,
        request: &ApproveMandateRequest,
    ) -> Result<ApproveMandateResponse, Fault> {
        let person = session_party(admitted)?;
        let approval = admitted.evidence().approval().map(Approved::id);
        let approval = approval.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let once = Once::of(admitted, request)?;
        self.boundaries.step_boundary(Boundary::new(
            "market.ApproveMandate",
            "answered",
            Moment::BeforeChange,
        ));
        let first = ctx
            .transaction_boxed(Cause::operation("market.ApproveMandate"), |tx| {
                let once = &once;
                Box::pin(async move { once.first::<ApproveMandateResponse>(tx).await })
            })
            .await?;
        let answer = match first {
            Some(first) => first,
            None => {
                self.make_mandate(ctx, &once, person, approval, request)
                    .await?
            }
        };
        self.hand_to_engine(ctx, answer.mandate_id).await?;
        Ok(answer)
    }

    async fn make_mandate(
        &self,
        ctx: &mut Context,
        once: &Once,
        person: PartyId,
        approval: ApprovalId,
        request: &ApproveMandateRequest,
    ) -> Result<ApproveMandateResponse, Fault> {
        let app = request.mini_app_id.to_string();
        let (most, sum) = (request.max_per_charge, request.max_per_period);
        if most.currency() != sum.currency() || most.minor_units() > sum.minor_units() {
            return Err(Fault::invalid("max_per_charge"));
        }
        self.may_pay(ctx, person, &app).await?;
        let id = MandateId::new(&*self.clock, &*self.random);
        let number = letters(&*self.random, 26);
        self.boundaries.step_boundary(Boundary::new(
            "market.ApproveMandate",
            "put_mandate",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation("market.ApproveMandate"), |tx| {
                let (app, number) = (&app, &number);
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok(first);
                    }
                    let partner = self.offered(tx, app, person).await?.partner;
                    let (mandate, party) = (id.to_string(), person.to_string());
                    let approval = approval.to_string();
                    let to = request.valid_to.to_string();
                    let values = (
                        &*mandate,
                        &*party,
                        &*partner,
                        &**app,
                        &*approval,
                        most.currency().code(),
                        most.minor_units(),
                        sum.minor_units(),
                        request.period.code(),
                        &*to,
                    );
                    tx.run::<InsertMandate>(values).await?;
                    tx.optional::<NumberPayer>((&party, &partner, number))
                        .await?;
                    let state = MarketMandateState::Active;
                    changed(tx, &mandate, person, &partner, state).await?;
                    let answer = ApproveMandateResponse { mandate_id: id };
                    once.keep(tx, &answer).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await;
        match done {
            // A rule of the database: the limit of the partner, the currency or the end.
            Err(Fault::Database(DbError::NotAllowed)) => Err(MarketError::MandateLimit.into()),
            done => done,
        }
    }

    /// `movement.PutMandate` for a mandate that runs; a repeat gives it again.
    async fn hand_to_engine(&self, ctx: &mut Context, id: MandateId) -> Result<(), Fault> {
        let found = self.terms(ctx, &id.to_string()).await?;
        let Some(terms) = found.filter(|terms| terms.running) else {
            return Ok(());
        };
        let ask = MandateAsk {
            mandate: id,
            approval: terms.approval,
            payer: terms.party,
            shop: terms.shop,
            max_per_charge: terms.max_per_charge,
            max_per_period: terms.max_per_period,
            period: terms.period,
            valid_to: terms.valid_to,
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.ApproveMandate",
            "engine",
            Moment::BeforeSending,
        ));
        self.outside.put_mandate(&ask).await?;
        Ok(())
    }

    pub(crate) async fn charge(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChargeMandate>,
        request: &ChargeMandateRequest,
    ) -> Result<ChargeMandateResponse, Fault> {
        let partner = self.calling(ctx, admitted).await?.serving()?;
        let id = request.mandate_id.to_string();
        let terms = self.terms(ctx, &id).await?;
        let terms = terms.filter(|terms| terms.partner == partner);
        let terms = terms.ok_or(Fault::not_found())?;
        self.boundaries.step_boundary(Boundary::new(
            "market.ChargeMandate",
            "customer",
            Moment::BeforeSending,
        ));
        if !self.outside.in_order(terms.party).await? {
            return Err(MarketError::MandateLimit.into());
        }
        let (movement, done) = self.take_charge(ctx, admitted, request, &partner).await?;
        let answer = serde_json::json!({ "movementId": movement });
        let answer: ChargeMandateResponse = read_answer(&answer.to_string())?;
        if done {
            return Ok(answer);
        }
        let ask = ChargeAsk {
            movement: answer.movement_id,
            mandate: request.mandate_id,
            approval: terms.approval,
            payer: terms.party,
            shop: terms.shop,
            amount: request.amount,
            fee_code: terms.fee_code,
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.ChargeMandate",
            "send",
            Moment::BeforeSending,
        ));
        match self.outside.charge(&ask).await? {
            Sent::Accepted => Ok(answer),
            Sent::Refused(refused) => {
                self.free_charge(ctx, &movement).await?;
                Err(Fault::Passed(refused))
            }
        }
    }

    /// The movement of this charge, and whether it is already done.
    async fn take_charge(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChargeMandate>,
        request: &ChargeMandateRequest,
        partner: &str,
    ) -> Result<(String, bool), Fault> {
        let once = Once::of(admitted, request)?;
        let movement = MovementId::new(&*self.clock, &*self.random).to_string();
        let id = request.mandate_id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.ChargeMandate",
            "charge",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.ChargeMandate"), |tx| {
            let (once, movement, id) = (&once, &movement, &id);
            Box::pin(async move {
                let first = once.first::<ChargeMandateResponse>(tx).await?;
                let values = (
                    &**id,
                    partner,
                    &**movement,
                    request.reference.as_str(),
                    request.amount.minor_units(),
                    request.amount.currency().code(),
                );
                let row = tx.optional::<TakeCharge>(values).await?;
                let (outcome, movement) = row.ok_or(Fault::Damaged("charge"))?;
                let movement = match (&*outcome, movement) {
                    ("NEW" | "ASKED" | "DONE", Some(movement)) => movement,
                    ("CONFLICT", _) => return Err(MarketError::ReferenceConflict.into()),
                    ("NOT_FOUND", _) => return Err(Fault::not_found()),
                    _ => return Err(MarketError::MandateLimit.into()),
                };
                if first.is_none() {
                    let answer = serde_json::json!({ "movementId": movement });
                    let answer: ChargeMandateResponse = read_answer(&answer.to_string())?;
                    once.keep(tx, &answer).await?;
                }
                Ok::<_, Fault>((movement, outcome == "DONE"))
            })
        })
        .await
    }

    async fn free_charge(&self, ctx: &mut Context, movement: &str) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.ChargeMandate",
            "free",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.ChargeMandate"), |tx| {
            Box::pin(async move {
                tx.optional::<FinishCharge>((movement, false, 0, None))
                    .await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Who may end: the customer, the partner of the mandate or staff. Nothing says so of
    /// anybody else's mandate that it exists.
    async fn ender<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
    ) -> Result<Ender, Fault> {
        if is_staff(admitted) {
            return Ok(Ender::Staff);
        }
        if admitted.principal().acting_for().is_none() {
            return Ok(Ender::Customer(session_party(admitted)?.to_string()));
        }
        self.acting(admitted, "company.partner.create").await?;
        Ok(Ender::Partner(self.calling(ctx, admitted).await?.id))
    }

    pub(crate) async fn end_terms(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndMandate>,
        request: &EndMandateRequest,
    ) -> Result<EndMandateResponse, Fault> {
        let who = self.ender(ctx, admitted).await?;
        let once = Once::of(admitted, request)?;
        let id = request.mandate_id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.EndMandate",
            "end_mandate",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("market.EndMandate"), |tx| {
                let (once, id, who) = (&once, &id, &who);
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok(first);
                    }
                    let row = tx.optional::<LockMandate>((id,)).await?;
                    let (party, partner, state) = row.ok_or(Fault::not_found())?;
                    if !who.may_end(&party, &partner) {
                        return Err(Fault::not_found());
                    }
                    let ended = MarketMandateState::Ended;
                    if state == "active" {
                        tx.run::<EndMandateOf>((id,)).await?;
                        let person = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
                        changed(tx, id, person, &partner, ended).await?;
                    }
                    let answer = EndMandateResponse { state: ended };
                    once.keep(tx, &answer).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "market.EndMandate",
            "engine",
            Moment::BeforeSending,
        ));
        self.outside.end_mandate(request.mandate_id).await?;
        Ok(answer)
    }
}

enum Ender {
    Staff,
    Customer(String),
    Partner(String),
}

impl Ender {
    fn may_end(&self, party: &str, partner: &str) -> bool {
        match self {
            Self::Staff => true,
            Self::Customer(own) => own == party,
            Self::Partner(own) => own == partner,
        }
    }
}
