// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cash-in (AGT-050..056, AGT-123). This module moves no money: it asks `movement` for a
//! quote, records it, and learns from [`AgentModule::service_ended`] how it ended.

use kit_contract::{Admitted, Principal, UuidText};
use kit_db::{At, Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId};
use kit_money::Money;

use crate::change::change;
use crate::core::{Need, Outlet, Use, money, person};
use crate::fault::{DAMAGED, Fault, settled};
use crate::once::Once;
use crate::queries::{
    CountLookup, DayOfCustomer, Offers, OpenShiftAt, PrepareService, RebalanceMoved, ServiceEnded,
    SetStranger,
};
use crate::{
    AgentError, AgentModule, AgentPayer, AgentQuote, Answer, Customer, CustomerBy, Outside,
    PrepareCashInRequest, PrepareCashInResponse, Quote, QuoteAsk, Service,
    SetStrangerDepositsRequest, SetStrangerDepositsResponse, Unanswered, Values, op,
};

/// A service as it is to be recorded.
pub(crate) struct Record {
    pub(crate) kind: &'static str,
    pub(crate) outlet: String,
    pub(crate) actor: Option<String>,
    pub(crate) customer: String,
    pub(crate) currency: String,
    pub(crate) amount: i64,
    pub(crate) quote: Quote,
    pub(crate) own: bool,
    pub(crate) own_limit: i64,
    pub(crate) stranger: bool,
    pub(crate) identity: bool,
    pub(crate) payer: Option<String>,
    pub(crate) offset: i64,
}

impl Record {
    pub(crate) async fn store(&self, tx: &mut Tx<'_>, now: At) -> Result<(), Fault> {
        let q = &self.quote;
        let row = serde_json::json!({
            "quote": q.id, "kind": self.kind, "outlet": self.outlet, "actor": self.actor,
            "customer": self.customer, "currency": self.currency, "amount": self.amount,
            "fee": q.fee_minor, "tax": q.tax_minor, "commission": q.commission_minor,
            "commission_tax": q.commission_tax_minor, "own": self.own,
            "own_limit": self.own_limit, "stranger": self.stranger, "identity": self.identity,
            "payer": self.payer, "offset": self.offset,
        })
        .to_string();
        let (outcome,) = tx
            .optional::<PrepareService>((&*row, now))
            .await?
            .ok_or(DAMAGED)?;
        settled(&outcome)
    }

    /// The figures shown before approval (AGT-070).
    pub(crate) fn shown(&self, commission: bool) -> Result<AgentQuote, Fault> {
        let q = &self.quote;
        let total = self
            .amount
            .checked_add(q.fee_minor)
            .and_then(|t| t.checked_add(q.tax_minor))
            .ok_or(DAMAGED)?;
        let shown = |minor| money(&self.currency, minor);
        Ok(AgentQuote {
            quote_id: UuidText::parse(&q.id).map_err(|_| DAMAGED)?,
            amount: shown(self.amount)?,
            fee: shown(q.fee_minor)?,
            tax: shown(q.tax_minor)?,
            total: shown(total)?,
            commission: commission.then(|| shown(q.commission_minor)).transpose()?,
        })
    }
}

/// A whole number of the smallest amount in cash, in the currency of the float (AGT-123).
pub(crate) fn cash_amount(amount: Money, values: &Values) -> Result<i64, Fault> {
    let minor = amount.minor_units();
    if amount.currency().code() != values.currency || minor <= 0 {
        return Err(GeneralError::InvalidRequest { field: "amount" }.into());
    }
    let rest = minor.checked_rem(values.cash_step_minor).ok_or(DAMAGED)?;
    if rest != 0 {
        let smaller = minor.checked_sub(rest).ok_or(DAMAGED)?;
        let larger = smaller.checked_add(values.cash_step_minor).ok_or(DAMAGED)?;
        let named = |minor| money(&values.currency, minor);
        return Err(AgentError::NotPayableInCash {
            smaller: named(smaller)?,
            larger: named(larger)?,
        }
        .into());
    }
    Ok(minor)
}

impl<O: Outside> AgentModule<O> {
    /// What every cash service at the counter needs: the hours of the actor, the place and
    /// device, the training, the service at this outlet and an open shift (AGT-090, AGT-091).
    pub(crate) async fn counter(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        outlet: &Outlet,
        fix: &crate::AgentFix,
        service: &'static str,
        values: &Values,
    ) -> Result<(), Fault> {
        self.on_duty(ctx, principal, outlet).await?;
        self.serving(ctx, principal, outlet, fix, values).await?;
        if outlet.lapsed {
            return Err(AgentError::TrainingRequired.into());
        }
        self.offers(ctx, outlet, service, values).await?;
        self.open_at(ctx, principal, outlet).await
    }

    pub(crate) async fn offers(
        &self,
        ctx: &mut Context,
        outlet: &Outlet,
        service: &'static str,
        values: &Values,
    ) -> Result<(), Fault> {
        let id = outlet.id.to_string();
        let found = ctx
            .read_boxed(|tx| {
                let id = &id;
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Offers>((id, service)).await?) })
            })
            .await?;
        let kind = if service == "cash_in" {
            crate::Kind::CashIn
        } else {
            crate::Kind::CashOut
        };
        let class = crate::application::class_of(values, &outlet.class)?;
        let narrowed = values.narrowings.iter().any(|n| {
            n.class_code == outlet.class
                && n.from <= self.clock.now()
                && !n.services.contains(&kind)
        });
        if found != Some((true,)) || !class.services.contains(&kind) || narrowed {
            return Err(AgentError::ServiceNotInClass.into());
        }
        Ok(())
    }

    pub(crate) async fn open_at(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        outlet: &Outlet,
    ) -> Result<(), Fault> {
        let (id, actor) = (outlet.id.to_string(), person(principal)?.to_string());
        let found = ctx
            .read_boxed(|tx| {
                let (id, actor) = (&id, &actor);
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<OpenShiftAt>((actor, id)).await?) },
                )
            })
            .await?;
        found
            .map(|_| ())
            .ok_or_else(|| AgentError::ShiftRequired.into())
    }

    /// Whether the customer is the actor, the agent or a relative of one of them.
    pub(crate) async fn own_deal(
        &self,
        actor: PartyId,
        agent: PartyId,
        customer: PartyId,
    ) -> Result<bool, Fault> {
        Ok(customer == actor
            || customer == agent
            || self.outside.related(actor, customer).await?
            || self.outside.related(agent, customer).await?)
    }

    /// Refuses an own deal above the limit and reports it (AGT-056).
    pub(crate) async fn not_self_dealing(
        &self,
        actor: PartyId,
        customer: PartyId,
        amount: i64,
        values: &Values,
    ) -> Result<(), Fault> {
        if amount <= values.self_dealing_limit {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "agent.SelfDealing",
            "report",
            Moment::BeforeSending,
        ));
        self.outside.report_self_dealing(actor, customer).await?;
        Err(AgentError::SelfDealing.into())
    }

    /// The same question for every cause, after the look-up was counted (AGT-051).
    pub(crate) async fn find_customer(
        &self,
        ctx: &mut Context,
        actor: PartyId,
        by: CustomerBy<'_>,
        values: &Values,
    ) -> Result<Customer, Fault> {
        let who = actor.to_string();
        let now = At(self.clock.now());
        let limit = i64::from(values.lookups_per_hour);
        self.boundaries
            .step_boundary(Boundary::new("agent.Lookup", "count", Moment::BeforeChange));
        let within = ctx
            .transaction_boxed(Cause::operation("agent.Lookup"), |tx| {
                let who = &who;
                Box::pin(async move {
                    let found = tx.optional::<CountLookup>((who, now, limit)).await?;
                    Ok::<_, Fault>(found.ok_or(DAMAGED)?.0)
                })
            })
            .await?;
        if !within {
            let after = core::time::Duration::from_secs(3600);
            return Err(GeneralError::TooManyRequests { after }.into());
        }
        let found = self.outside.customer(by).await?;
        found.ok_or_else(|| AgentError::CustomerCannotReceive.into())
    }

    async fn customer_day(
        &self,
        ctx: &mut Context,
        customer: &str,
        kind: &'static str,
        offset: i64,
    ) -> Result<i64, Fault> {
        let now = At(self.clock.now());
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let params = (customer, kind, now, offset);
                    Ok::<_, Fault>(tx.optional::<DayOfCustomer>(params).await?)
                })
            })
            .await?;
        Ok(found.ok_or(DAMAGED)?.0)
    }

    /// Whether the day of the customer, with this amount, reaches the threshold.
    pub(crate) async fn reaches(
        &self,
        ctx: &mut Context,
        customer: &str,
        kind: &'static str,
        amount: i64,
        threshold: i64,
        offset: i64,
    ) -> Result<bool, Fault> {
        let day = self.customer_day(ctx, customer, kind, offset).await?;
        Ok(day.saturating_add(amount) >= threshold)
    }

    /// The reference of the identity of another person who pays in (AGT-052, AGT-082). What the
    /// request says about the payer is never guessed: the customer comes with no identity, and
    /// another person with all of it.
    async fn payer(&self, r: &PrepareCashInRequest) -> Result<Option<String>, Fault> {
        if r.payer == AgentPayer::Customer {
            let given = r.payer_name.is_some()
                || r.payer_document_type.is_some()
                || r.payer_document_number.is_some();
            return if given {
                Err(GeneralError::InvalidRequest { field: "payer" }.into())
            } else {
                Ok(None)
            };
        }
        let missing = |field| GeneralError::InvalidRequest { field };
        let name = r.payer_name.as_ref().ok_or(missing("payerName"))?;
        let kind = r
            .payer_document_type
            .as_ref()
            .ok_or(missing("payerDocumentType"))?;
        let number = r
            .payer_document_number
            .as_ref()
            .ok_or(missing("payerDocumentNumber"))?;
        self.boundaries.step_boundary(Boundary::new(
            "agent.PrepareCashIn",
            "payer",
            Moment::BeforeSending,
        ));
        let kept = self.outside.keep_payer(name, kind.as_str(), number).await?;
        Ok(Some(kept))
    }

    pub(crate) async fn quote_of(&self, ask: QuoteAsk) -> Result<Quote, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "agent.PrepareCash",
            "quote",
            Moment::BeforeSending,
        ));
        let quote = self
            .outside
            .quote(ask)
            .await?
            .ok_or(GeneralError::NotAllowed)?;
        let sound = quote.fee_minor >= 0
            && quote.tax_minor >= 0
            && (0..=quote.commission_minor).contains(&quote.commission_tax_minor);
        if sound { Ok(quote) } else { Err(DAMAGED) }
    }

    pub(crate) async fn cash_in(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareCashIn>,
        r: PrepareCashInRequest,
    ) -> Result<PrepareCashInResponse, Fault> {
        let principal = admitted.principal();
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("cash"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        self.counter(ctx, principal, &outlet, &r.fix, "cash_in", &values)
            .await?;
        let amount = cash_amount(r.amount, &values)?;
        let actor = person(principal)?;
        let by = match (&r.customer_phone, &r.receive_code) {
            (Some(phone), None) => CustomerBy::Phone(phone.reveal_for(&Use)),
            (None, Some(code)) => CustomerBy::ReceiveCode(code.as_str()),
            _ => {
                return Err(GeneralError::InvalidRequest {
                    field: "customerPhone",
                }
                .into());
            }
        };
        let customer = self.find_customer(ctx, actor, by, &values).await?;
        let own = self.own_deal(actor, outlet.agent, customer.party).await?;
        if own {
            self.not_self_dealing(actor, customer.party, amount, &values)
                .await?;
        }
        let stranger = r.payer == AgentPayer::Other;
        let offset = values.utc_offset_seconds;
        let who = customer.party.to_string();
        let payer = self.payer(&r).await?;
        let float = outlet.float.ok_or(AgentError::FloatTooLow)?;
        let ask = QuoteAsk {
            service: Service::CashIn,
            from: float,
            to: Some(customer.wallet),
            account: None,
            amount_minor: amount,
            actor,
            agent: outlet.agent,
            outlet: outlet.id,
            customer: Some(customer.party),
            payer_code: None,
        };
        let quote = self.quote_of(ask).await?;
        let balance = self.outside.balance(float).await?;
        if balance.stale || balance.available_minor < amount {
            return Err(AgentError::FloatTooLow.into());
        }
        let record = Record {
            kind: "cash_in",
            outlet: outlet.id.to_string(),
            actor: Some(actor.to_string()),
            customer: who,
            currency: values.currency.clone(),
            amount,
            quote,
            own,
            own_limit: values.self_dealing_limit,
            stranger,
            identity: false,
            payer,
            offset,
        };
        let response = PrepareCashInResponse {
            quote: record.shown(true)?,
            masked_name: kit_contract::Masked::parse(&customer.masked.to_string())
                .map_err(|_| DAMAGED)?,
        };
        let now = At(self.clock.now());
        let (record, response) = (&record, &response);
        change!(self, ctx, once, "agent.PrepareCashIn", tx => {
            record.store(tx, now).await?;
            response.clone()
        })
    }

    pub(crate) async fn stranger_deposits(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetStrangerDeposits>,
        r: SetStrangerDepositsRequest,
    ) -> Result<SetStrangerDepositsResponse, Fault> {
        let party = person(admitted.principal())?.to_string();
        let once = Once::of(admitted, &r)?;
        if let Some(first) = once.take(tx).await? {
            return Ok(first);
        }
        tx.run::<SetStranger>((&party, r.allowed)).await?;
        let answer = SetStrangerDepositsResponse { allowed: r.allowed };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Records how a quoted cash service ended, as `movement` says it. A second time changes
    /// nothing.
    ///
    /// # Errors
    /// Where the database does not answer.
    pub async fn service_ended(
        &self,
        ctx: &mut Context,
        quote: UuidText,
        movement: MovementId,
        completed: bool,
    ) -> Answer<()> {
        let (quote, movement) = (quote.as_str(), movement.to_string());
        let now = At(self.clock.now());
        let timeout = self
            .values()
            .await
            .map_err(|_| Unanswered)?
            .handover_timeout_seconds;
        self.boundaries.step_boundary(Boundary::new(
            "agent.ServiceEnded",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.ServiceEnded"), |tx| {
            let movement = &movement;
            Box::pin(async move {
                let params = (quote, &**movement, completed, now, timeout);
                tx.optional::<ServiceEnded>(params).await?;
                if completed {
                    tx.optional::<RebalanceMoved>((quote, movement)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(|_| Unanswered)
    }
}
