// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rebalancing requests (AGT-040..043). The states and who wins stand in the database.

use kit_contract::{Admitted, Principal, UuidText};
use kit_db::{At, Context};
use kit_errors::GeneralError;
use kit_ids::OutletId;

use crate::change::change;
use crate::core::{Need, Outlet, agent_of, code, read, read_id, tell};
use crate::fault::{DAMAGED, Fault, NOT_FOUND, settled};
use crate::once::Once;
use crate::queries::{RebalanceSides, RebalanceStep, RequestFloatOf};
use crate::{
    AcceptRequestRequest, AcceptRequestResponse, AgentError, AgentEvent, AgentModule,
    AgentRebalanceRequested, AgentRequestKind, AgentRequestStep, CancelRequestRequest,
    CancelRequestResponse, ConfirmCashRequest, ConfirmCashResponse, Outside, RequestFloatRequest,
    RequestFloatResponse, UpdateRequestRequest, UpdateRequestResponse, op,
};

/// One step of a request at one outlet.
macro_rules! step {
    ($module:ident, $ctx:ident, $once:ident, $name:literal, $answer:ty, $request:expr,
     $outlet:expr, $step:expr, $timeout:expr) => {{
        let (request, outlet, step, timeout) = ($request, $outlet, $step, $timeout);
        let now = At($module.clock.now());
        change!($module, $ctx, $once, $name, tx => {
            let params = (request, outlet, step, now, timeout);
            let (outcome, answer) = tx.optional::<RebalanceStep>(params).await?.ok_or(DAMAGED)?;
            settled(&outcome)?;
            read::<$answer>(answer.as_deref().ok_or(DAMAGED)?)?
        })
    }};
}

impl<O: Outside> AgentModule<O> {
    /// The outlet of the request at which the person holds the right `float`.
    async fn side(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &UuidText,
    ) -> Result<Outlet, Fault> {
        let request = request.as_str();
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<RebalanceSides>((request,)).await?) },
                )
            })
            .await?;
        let (requester, helper) = found.ok_or(NOT_FOUND)?;
        for id in core::iter::once(requester).chain(helper) {
            let id: OutletId = read_id(&id)?;
            match self
                .outlet_for(ctx, principal, id, Need::Right("float"))
                .await
            {
                Ok(outlet) => return Ok(outlet),
                Err(Fault::Db) => return Err(Fault::Db),
                Err(_) => {}
            }
        }
        Err(NOT_FOUND)
    }

    pub(crate) async fn request_float_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestFloat>,
        r: RequestFloatRequest,
    ) -> Result<RequestFloatResponse, Fault> {
        let principal = admitted.principal();
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("float"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        if outlet.agent_state != "active" || outlet.state != "open" {
            return Err(AgentError::OutletNotAvailable.into());
        }
        let values = self.values().await?;
        if r.amount.currency().code() != values.currency || r.amount.minor_units() <= 0 {
            return Err(GeneralError::InvalidRequest { field: "amount" }.into());
        }
        let kind = match r.kind {
            AgentRequestKind::NeedFloat => "need_float",
            AgentRequestKind::ExcessCash => "excess_cash",
            AgentRequestKind::NeedCash => "need_cash",
        };
        let now = At(self.clock.now());
        let id = r.outlet_id.to_string();
        let (id, values, outlet_id, amount) = (&*id, &values, r.outlet_id, r.amount);
        let needed = At(r.needed_by);
        change!(self, ctx, once, "agent.RequestFloat", tx => {
            let params = (id, kind, &*values.currency, amount.minor_units(), needed, now,
                values.rebalance_lifetime_seconds, i64::from(values.rebalance_open_max));
            let (outcome, answer) = tx.optional::<RequestFloatOf>(params).await?.ok_or(DAMAGED)?;
            settled(&outcome)?;
            let answer = read::<RequestFloatResponse>(answer.as_deref().ok_or(DAMAGED)?)?;
            let (agent_id, super_agent_id) = agent_of(tx, id).await?;
            let event = AgentRebalanceRequested {
                agent_id,
                super_agent_id,
                request_id: answer.request.request_id.clone(),
                outlet_id,
                kind: code(kind)?,
                amount,
            };
            tell(tx, id, AgentEvent::RebalanceRequested(event)).await?;
            answer
        })
    }

    pub(crate) async fn accept_request_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AcceptRequest>,
        r: AcceptRequestRequest,
    ) -> Result<AcceptRequestResponse, Fault> {
        let principal = admitted.principal();
        let helper = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("float"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        if helper.agent_state != "active" || helper.state != "open" {
            return Err(AgentError::OutletNotAvailable.into());
        }
        let request = r.request_id.as_str();
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<RebalanceSides>((request,)).await?) },
                )
            })
            .await?;
        // Only an outlet nearby, or the super-agent, sees the request (AGT-040).
        let (requester, _) = found.ok_or(NOT_FOUND)?;
        let (requester, _) = self.outlet(ctx, read_id(&requester)?, "").await?;
        let radius = self.values().await?.rebalance_radius_metres;
        let superior = self
            .agent(ctx, requester.agent)
            .await?
            .and_then(|a| a.superior);
        if superior != Some(helper.agent)
            && !crate::place::within(helper.place()?, requester.place()?, radius)
        {
            return Err(NOT_FOUND);
        }
        let outlet = r.outlet_id.to_string();
        step!(
            self,
            ctx,
            once,
            "agent.AcceptRequest",
            AcceptRequestResponse,
            request,
            &*outlet,
            "accept",
            0_i64
        )
    }

    pub(crate) async fn update_request_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UpdateRequest>,
        r: UpdateRequestRequest,
    ) -> Result<UpdateRequestResponse, Fault> {
        let side = self.side(ctx, admitted.principal(), &r.request_id).await?;
        let once = Once::of(admitted, &r)?;
        let step = match r.step {
            AgentRequestStep::OnTheWay => "on_the_way",
            AgentRequestStep::Withdraw => "withdraw",
        };
        let (request, outlet) = (r.request_id.as_str(), side.id.to_string());
        step!(
            self,
            ctx,
            once,
            "agent.UpdateRequest",
            UpdateRequestResponse,
            request,
            &*outlet,
            step,
            0_i64
        )
    }

    pub(crate) async fn confirm_cash_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ConfirmCash>,
        r: ConfirmCashRequest,
    ) -> Result<ConfirmCashResponse, Fault> {
        let side = self.side(ctx, admitted.principal(), &r.request_id).await?;
        let once = Once::of(admitted, &r)?;
        let timeout = self.values().await?.handover_timeout_seconds;
        let (request, outlet) = (r.request_id.as_str(), side.id.to_string());
        step!(
            self,
            ctx,
            once,
            "agent.ConfirmCash",
            ConfirmCashResponse,
            request,
            &*outlet,
            "confirm",
            timeout
        )
    }

    pub(crate) async fn cancel_request_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelRequest>,
        r: CancelRequestRequest,
    ) -> Result<CancelRequestResponse, Fault> {
        let side = self.side(ctx, admitted.principal(), &r.request_id).await?;
        let once = Once::of(admitted, &r)?;
        let (request, outlet) = (r.request_id.as_str(), side.id.to_string());
        step!(
            self,
            ctx,
            once,
            "agent.CancelRequest",
            CancelRequestResponse,
            request,
            &*outlet,
            "cancel",
            0_i64
        )
    }
}
