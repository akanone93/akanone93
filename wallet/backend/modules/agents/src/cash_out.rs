// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cash-out and the hand-over of cash (AGT-060..068). The states of a hand-over and who may
//! change them stand in the database.

use kit_contract::{Admitted, Caller};
use kit_db::{At, Context};
use kit_errors::GeneralError;
use kit_ids::{MovementId, OutletId, PartyId};

use crate::cash::{Record, cash_amount};
use crate::change::change;
use crate::core::{Need, Outlet, Use, person, read, read_id, signers};
use crate::fault::{DAMAGED, Fault, NOT_FOUND, settled};
use crate::once::Once;
use crate::queries::{
    Bound, ConfirmHandoverOf, DecideHandOverOf, HandOverJson, OutletByNumber, ReportNoCashOf,
};
use crate::{
    AgentError, AgentHandoverState, AgentModule, ConfirmHandoverRequest, ConfirmHandoverResponse,
    CustomerBy, DecideHandOverRequest, DecideHandOverResponse, GetHandOverRequest,
    GetHandOverResponse, Outside, PrepareCashOutRequest, PrepareCashOutResponse, QuoteAsk,
    ReportNoCashRequest, ReportNoCashResponse, Service, Values, op,
};

/// What a cash-out is asked with, after the checks of its way.
struct CashOut<'a> {
    outlet: Outlet,
    customer: PartyId,
    wallet: kit_ids::WalletId,
    actor: Option<PartyId>,
    amount: i64,
    payer_code: Option<&'a kit_contract::Token>,
}

impl<O: Outside> AgentModule<O> {
    /// The customer's own phone: the outlet by ID or number (AGT-060).
    async fn own_phone<'a>(
        &self,
        ctx: &mut Context,
        customer: PartyId,
        r: &PrepareCashOutRequest,
        values: &Values,
    ) -> Result<CashOut<'a>, Fault> {
        let missing = |field| GeneralError::InvalidRequest { field };
        if r.payer_code.is_some() || r.customer_phone.is_some() {
            return Err(missing("payerCode").into());
        }
        let id: OutletId = match (r.outlet_id, &r.outlet_number) {
            (Some(id), None) => id,
            (None, Some(number)) => {
                let number = number.as_str();
                let found = ctx
                    .read_boxed(|tx| {
                        Box::pin(async move {
                            Ok::<_, Fault>(tx.optional::<OutletByNumber>((number,)).await?)
                        })
                    })
                    .await?;
                read_id(&found.ok_or(AgentError::OutletUnknown)?.0)?
            }
            _ => return Err(missing("outletId").into()),
        };
        let (outlet, _) = self.outlet(ctx, id, "").await?;
        if outlet.agent_state != "active" || outlet.state != "open" {
            return Err(AgentError::OutletNotAvailable.into());
        }
        self.offers(ctx, &outlet, "cash_out", values).await?;
        let amount = cash_amount(r.amount, values)?;
        let found = self.outside.customer(CustomerBy::Party(customer)).await?;
        let found = found.ok_or(AgentError::CustomerCannotReceive)?;
        Ok(CashOut {
            outlet,
            customer,
            wallet: found.wallet,
            actor: None,
            amount,
            payer_code: None,
        })
    }

    /// At the counter with the customer's payer code (AGT-061).
    async fn at_counter<'a>(
        &self,
        ctx: &mut Context,
        principal: &kit_contract::Principal,
        r: &'a PrepareCashOutRequest,
        values: &Values,
    ) -> Result<CashOut<'a>, Fault> {
        let missing = |field| GeneralError::InvalidRequest { field };
        let id = r.outlet_id.ok_or(missing("outletId"))?;
        let outlet = self
            .outlet_for(ctx, principal, id, Need::Right("cash"))
            .await?;
        let fix = r.fix.as_ref().ok_or(missing("fix"))?;
        let code = r.payer_code.as_ref().ok_or(missing("payerCode"))?;
        let phone = r.customer_phone.as_ref().ok_or(missing("customerPhone"))?;
        self.counter(ctx, principal, &outlet, fix, "cash_out", values)
            .await?;
        let amount = cash_amount(r.amount, values)?;
        let actor = person(principal)?;
        let by = CustomerBy::Phone(phone.reveal_for(&Use));
        let found = self.find_customer(ctx, actor, by, values).await?;
        Ok(CashOut {
            outlet,
            customer: found.party,
            wallet: found.wallet,
            actor: Some(actor),
            amount,
            payer_code: Some(code),
        })
    }

    pub(crate) async fn cash_out(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareCashOut>,
        r: PrepareCashOutRequest,
    ) -> Result<PrepareCashOutResponse, Fault> {
        let principal = admitted.principal();
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        let asked = if principal.caller() == Caller::Customer {
            self.own_phone(ctx, person(principal)?, &r, &values).await?
        } else {
            self.at_counter(ctx, principal, &r, &values).await?
        };
        let actor = asked.actor.unwrap_or(asked.customer);
        // On the own phone the customer is no actor; the agent and relatives count.
        let side = asked.actor.unwrap_or(asked.outlet.agent);
        let own = self
            .own_deal(side, asked.outlet.agent, asked.customer)
            .await?;
        if own {
            self.not_self_dealing(side, asked.customer, asked.amount, &values)
                .await?;
        }
        let float = asked.outlet.float.ok_or(AgentError::OutletNotAvailable)?;
        let ask = QuoteAsk {
            service: Service::CashOut,
            from: asked.wallet,
            to: Some(float),
            account: None,
            amount_minor: asked.amount,
            actor,
            agent: asked.outlet.agent,
            outlet: asked.outlet.id,
            customer: Some(asked.customer),
            payer_code: asked.payer_code.cloned(),
        };
        let quote = self.quote_of(ask).await?;
        let offset = values.utc_offset_seconds;
        let customer = asked.customer.to_string();
        let threshold = values.cash_out_id_threshold;
        let identity = self
            .reaches(ctx, &customer, "cash_out", asked.amount, threshold, offset)
            .await?;
        let record = Record {
            kind: "cash_out",
            outlet: asked.outlet.id.to_string(),
            actor: asked.actor.map(|a| a.to_string()),
            customer,
            currency: values.currency.clone(),
            amount: asked.amount,
            quote,
            own,
            own_limit: values.self_dealing_limit,
            stranger: false,
            identity,
            payer: None,
            offset,
        };
        // The customer sees no commission (AGT-070).
        let response = PrepareCashOutResponse {
            quote: record.shown(record.actor.is_some())?,
        };
        let now = At(self.clock.now());
        let (record, response) = (&record, &response);
        change!(self, ctx, once, "agent.PrepareCashOut", tx => {
            record.store(tx, now).await?;
            response.clone()
        })
    }

    pub(crate) async fn confirm_handover_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ConfirmHandover>,
        r: ConfirmHandoverRequest,
    ) -> Result<ConfirmHandoverResponse, Fault> {
        let principal = admitted.principal();
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("cash"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        let device = principal.device().ok_or(AgentError::DeviceNotBound)?;
        let (device, id) = (device.id.to_string(), r.outlet_id.to_string());
        let bound = ctx
            .read_boxed(|tx| {
                let (device, id) = (&device, &id);
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Bound>((device, id)).await?) })
            })
            .await?;
        if bound != Some((true,)) {
            return Err(AgentError::DeviceNotBound.into());
        }
        let actor = person(principal)?;
        let movement = r.movement_id.to_string();
        let facts = serde_json::json!({
            "movement": movement, "outlet": id, "actor": actor.to_string(),
            "identity": r.identity_compared,
            "own": self.outside.related(actor, self.customer_of(ctx, r.movement_id).await?).await?,
            "own_limit": values.self_dealing_limit, "offset": values.utc_offset_seconds,
        })
        .to_string();
        let now = At(self.clock.now());
        let _ = outlet;
        let facts = &*facts;
        change!(self, ctx, once, "agent.ConfirmHandover", tx => {
            let found = tx.optional::<ConfirmHandoverOf>((facts, now)).await?;
            settled(&found.ok_or(DAMAGED)?.0)?;
            ConfirmHandoverResponse { state: AgentHandoverState::HandedOver }
        })
    }

    /// The customer of a cash-out; the actor where there is none, which is refused later.
    async fn customer_of(&self, ctx: &mut Context, movement: MovementId) -> Result<PartyId, Fault> {
        let movement = movement.to_string();
        let found = ctx
            .read_boxed(|tx| {
                let movement = &movement;
                Box::pin(async move {
                    let found = tx
                        .optional::<crate::queries::CustomerOf>((movement,))
                        .await?;
                    Ok::<_, Fault>(found)
                })
            })
            .await?;
        read_id(&found.ok_or(AgentError::CashNotDue)?.0)
    }

    pub(crate) async fn report_no_cash_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReportNoCash>,
        r: ReportNoCashRequest,
    ) -> Result<ReportNoCashResponse, Fault> {
        let customer = person(admitted.principal())?.to_string();
        let once = Once::of(admitted, &r)?;
        let movement = r.movement_id.to_string();
        let now = At(self.clock.now());
        let (movement, customer) = (&*movement, &*customer);
        change!(self, ctx, once, "agent.ReportNoCash", tx => {
            let found = tx.optional::<ReportNoCashOf>((movement, customer, now)).await?;
            settled(&found.ok_or(DAMAGED)?.0)?;
            ReportNoCashResponse { state: AgentHandoverState::Disputed }
        })
    }

    async fn hand_over(
        &self,
        ctx: &mut Context,
        movement: &str,
    ) -> Result<GetHandOverResponse, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<HandOverJson>((movement,)).await?) },
                )
            })
            .await?;
        read(&found.and_then(|(json,)| json).ok_or(NOT_FOUND)?)
    }

    pub(crate) async fn hand_over_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetHandOver>,
        r: GetHandOverRequest,
    ) -> Result<GetHandOverResponse, Fault> {
        let found = self.hand_over(ctx, &r.movement_id.to_string()).await?;
        self.outlet_for_staff(ctx, admitted.principal(), found.outlet_id)
            .await?;
        Ok(found)
    }

    pub(crate) async fn decide_hand_over_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideHandOver>,
        r: DecideHandOverRequest,
    ) -> Result<DecideHandOverResponse, Fault> {
        let principal = admitted.principal();
        let movement = r.movement_id.to_string();
        let found = self.hand_over(ctx, &movement).await?;
        self.outlet_for_staff(ctx, principal, found.outlet_id)
            .await?;
        let once = Once::of(admitted, &r)?;
        let staff = signers(principal)?;
        let now = At(self.clock.now());
        let (movement, staff, given) = (&*movement, &*staff, r.cash_given);
        change!(self, ctx, once, "agent.DecideHandOver", tx => {
            let found = tx.optional::<DecideHandOverOf>((movement, given, staff, now)).await?;
            settled(&found.ok_or(DAMAGED)?.0)?;
            DecideHandOverResponse { state: AgentHandoverState::Resolved }
        })
    }
}
