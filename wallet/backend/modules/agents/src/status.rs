// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Pause, closure and suspension, and assistants (AGT-011, AGT-113).

use kit_contract::{Admitted, Approval, Wire};
use kit_db::{At, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::change::change;
use crate::core::{Need, changed_state, outlet_record, person, read, record, staff};
use crate::fault::{CHANGED, DAMAGED, Fault, NOT_FOUND};
use crate::once::Once;
use crate::outlets::words;
use crate::queries::{
    AddAssistant, AssistantCount, AssistantJson, ChangeAssistant, LiftAgent, LiftOutlets,
    LockAgent, LockRow, RemoveAssistant, SetOutlet, SetState, SuspendOutlets,
};
use crate::{
    AddAssistantRequest, AddAssistantResponse, AgentAssistant, AgentError, AgentModule,
    AgentOutletAction, AgentStatusAction, Outside, Relation, RemoveAssistantRequest,
    RemoveAssistantResponse, SetAgentStatusRequest, SetAgentStatusResponse, SetOutletStatusRequest,
    SetOutletStatusResponse, UpdateAssistantRequest, UpdateAssistantResponse, Values, op,
};

/// Who lifts: two persons, or nothing.
pub(crate) fn two(principal: &kit_contract::Principal) -> Result<String, Fault> {
    let (first, second) = staff(principal)?;
    let second = second
        .filter(|s| *s != first)
        .ok_or(GeneralError::ApprovalRequired)?;
    Ok(format!("{first},{second}"))
}

impl<O: Outside> AgentModule<O> {
    pub(crate) async fn outlet_status(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetOutletStatus>,
        request: SetOutletStatusRequest,
    ) -> Result<SetOutletStatusResponse, Fault> {
        use AgentOutletAction as Action;
        let principal = admitted.principal();
        let by_staff = principal.party().is_none();
        let outlet = if by_staff {
            self.outlet_for_staff(ctx, principal, request.outlet_id)
                .await?
        } else {
            self.outlet_for(ctx, principal, request.outlet_id, Need::Right("manage"))
                .await?
        };
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let allowed = match request.action {
            Action::Suspend | Action::Lift => by_staff,
            Action::Close => true,
            _ => !by_staff,
        };
        // Only the agent or the staff close for good.
        let closing = request.action == Action::Close && !by_staff;
        if !allowed || closing && principal.party() != Some(outlet.agent) {
            return Err(GeneralError::NotAllowed.into());
        }
        let lifted = if request.action == Action::Lift {
            admitted
                .demand(&[Approval::FourEyes, Approval::Reason])
                .map_err(Fault::General)?;
            if outlet.agent_state != "active" {
                return Err(AgentError::OutletNotAvailable.into());
            }
            Some(two(principal)?)
        } else {
            None
        };
        let values = self.values().await?;
        let now = self.clock.now();
        let until = match request.action {
            Action::Pause => {
                let latest = At(now).later(std::time::Duration::from_secs(
                    u64::try_from(values.pause_max_seconds).map_err(|_| DAMAGED)?,
                ));
                let until = request.until.filter(|u| *u > now && At(*u) <= latest);
                Some(At(
                    until.ok_or(GeneralError::InvalidRequest { field: "until" })?
                ))
            }
            Action::CloseTemporarily => {
                let until = request.until.filter(|u| *u > now);
                Some(At(
                    until.ok_or(GeneralError::InvalidRequest { field: "until" })?
                ))
            }
            _ => None,
        };
        let (from, to) = match request.action {
            Action::Pause => ("open", "paused"),
            Action::Resume => ("paused", "open"),
            Action::CloseTemporarily => ("open,paused", "closed_temporarily"),
            Action::Reopen => ("closed_temporarily", "open"),
            // An agent cannot close its way out of a suspension.
            Action::Close if by_staff => {
                ("setup,open,paused,closed_temporarily,suspended", "closed")
            }
            Action::Close => ("setup,open,paused,closed_temporarily", "closed"),
            Action::Suspend => ("setup,open,paused,closed_temporarily", "suspended"),
            Action::Lift => ("suspended", "setup"),
        };
        let reason = request
            .reason_code
            .as_ref()
            .map_or("requested", |c| c.as_str())
            .to_owned();
        let id = request.outlet_id.to_string();
        let (id, reason, lifted) = (&id, &reason, &lifted);
        let answer = change!(self, ctx, once, "agent.SetOutletStatus", tx => {
            tx.optional::<LockRow>((id,)).await?;
            let params = (id.as_str(), from, to, Some(reason.as_str()), until, lifted.as_deref());
            let (old,) = tx.optional::<SetOutlet>(params).await?.ok_or(CHANGED)?;
            changed_state(tx, id, &old, to, reason).await?;
            SetOutletStatusResponse { outlet: outlet_record(tx, id).await? }
        })?;
        // The state stands; a restriction that gets no answer is set by the next run.
        let _later = self.restrictions(ctx, 100).await;
        self.advance(ctx, outlet.agent).await?;
        Ok(answer)
    }

    pub(crate) async fn agent_status(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetAgentStatus>,
        request: SetAgentStatusRequest,
    ) -> Result<SetAgentStatusResponse, Fault> {
        let principal = admitted.principal();
        staff(principal)?;
        self.not_own(principal, request.agent_id).await?;
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let lifted = if request.action == AgentStatusAction::Lift {
            admitted
                .demand(&[Approval::FourEyes, Approval::Reason])
                .map_err(Fault::General)?;
            Some(two(principal)?)
        } else {
            None
        };
        let agent = self.agent(ctx, request.agent_id).await?.ok_or(NOT_FOUND)?;
        let reason = request.reason_code.as_str().to_owned();
        let party = agent.party.to_string();
        let (row, reason, party, lifted) = (agent.row, &reason, &party, &lifted);
        let answer = change!(self, ctx, once, "agent.SetAgentStatus", tx => {
            tx.optional::<LockAgent>((row,)).await?;
            match lifted {
                None => {
                    let params = (row, "active", "suspended", Some(reason.as_str()));
                    tx.optional::<SetState>(params).await?.ok_or(CHANGED)?;
                    changed_state(tx, party, "active", "suspended", reason).await?;
                    for (outlet,) in tx.all::<SuspendOutlets>((row, reason)).await? {
                        changed_state(tx, &outlet, "open", "suspended", reason).await?;
                    }
                }
                Some(signers) => {
                    tx.optional::<LiftAgent>((row, signers)).await?.ok_or(CHANGED)?;
                    changed_state(tx, party, "suspended", "active", reason).await?;
                    for (outlet,) in tx.all::<LiftOutlets>((row, signers)).await? {
                        changed_state(tx, &outlet, "suspended", "open", reason).await?;
                    }
                }
            }
            SetAgentStatusResponse { agent: record(tx, row).await? }
        })?;
        let _later = self.restrictions(ctx, 100).await;
        Ok(answer)
    }

    pub(crate) async fn add_assistant_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddAssistant>,
        r: AddAssistantRequest,
    ) -> Result<AddAssistantResponse, Fault> {
        let principal = admitted.principal();
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Owner)
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let (per, day) = limits(&self.values().await?, r.limit_per_service, r.limit_per_day)?;
        if r.party_id == outlet.agent {
            return Err(GeneralError::InvalidRequest { field: "partyId" }.into());
        }
        let most = self.assistants_allowed(&outlet).await?;
        let (id, party) = (r.outlet_id.to_string(), r.party_id.to_string());
        let row = outlet.row;
        let count = ctx
            .read_boxed(|tx| {
                let party = &party;
                Box::pin(async move {
                    Ok::<_, Fault>(tx.optional::<AssistantCount>((row, party)).await?)
                })
            })
            .await?;
        if count.ok_or(DAMAGED)?.0 >= most {
            return Err(AgentError::AssistantLimit.into());
        }
        self.boundaries.step_boundary(Boundary::new(
            "agent.AddAssistant",
            "relation",
            Moment::BeforeSending,
        ));
        self.outside
            .relate(Relation::AssistantOf, &party, &id)
            .await?;
        let rights = words(r.rights.iter().map(|x| x.code()));
        let hours =
            serde_json::Value::Array(r.working_hours.iter().map(Wire::write).collect()).to_string();
        let currency = r.limit_per_day.currency().code().to_owned();
        let (id, party, rights, hours, currency) = (&id, &party, &rights, &hours, &currency);
        change!(self, ctx, once, "agent.AddAssistant", tx => {
            tx.optional::<LockAgent>((row,)).await?;
            if tx.optional::<AssistantCount>((row, party)).await?.ok_or(DAMAGED)?.0 >= most {
                return Err(AgentError::AssistantLimit.into());
            }
            tx.optional::<AddAssistant>((id, party, rights, per, day, currency, hours))
                .await?.ok_or(CHANGED)?;
            AddAssistantResponse { assistant: assistant(tx, id, party).await? }
        })
    }

    async fn assistants_allowed(&self, outlet: &crate::core::Outlet) -> Result<i64, Fault> {
        let values = self.values().await?;
        Ok(i64::from(
            crate::application::class_of(&values, &outlet.class)?.max_assistants,
        ))
    }

    pub(crate) async fn change_assistant(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UpdateAssistant>,
        r: UpdateAssistantRequest,
    ) -> Result<UpdateAssistantResponse, Fault> {
        self.outlet_for(ctx, admitted.principal(), r.outlet_id, Need::Owner)
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let (per, day) = limits(&self.values().await?, r.limit_per_service, r.limit_per_day)?;
        let (id, party) = (r.outlet_id.to_string(), r.party_id.to_string());
        let rights = words(r.rights.iter().map(|x| x.code()));
        let hours =
            serde_json::Value::Array(r.working_hours.iter().map(Wire::write).collect()).to_string();
        let currency = r.limit_per_day.currency().code().to_owned();
        let active = r.active;
        let (id, party, rights, hours, currency) = (&id, &party, &rights, &hours, &currency);
        change!(self, ctx, once, "agent.UpdateAssistant", tx => {
            let params = (id.as_str(), party.as_str(), rights.as_str(), per, day, currency.as_str(),
                hours.as_str(), active);
            tx.optional::<ChangeAssistant>(params).await?.ok_or(NOT_FOUND)?;
            UpdateAssistantResponse { assistant: assistant(tx, id, party).await? }
        })
    }

    pub(crate) async fn end_assistant(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveAssistant>,
        r: RemoveAssistantRequest,
    ) -> Result<RemoveAssistantResponse, Fault> {
        self.outlet_for(ctx, admitted.principal(), r.outlet_id, Need::Owner)
            .await?;
        let _actor: PartyId = person(admitted.principal())?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let (id, party) = (r.outlet_id.to_string(), r.party_id.to_string());
        self.boundaries.step_boundary(Boundary::new(
            "agent.RemoveAssistant",
            "relation",
            Moment::BeforeSending,
        ));
        self.outside
            .unrelate(Relation::AssistantOf, &party, &id)
            .await?;
        let (id, party) = (&id, &party);
        change!(self, ctx, once, "agent.RemoveAssistant", tx => {
            tx.optional::<RemoveAssistant>((id, party)).await?.ok_or(NOT_FOUND)?;
            RemoveAssistantResponse { assistant: assistant(tx, id, party).await? }
        })
    }
}

/// Both limits in the currency of the float, the one per service not above the one per day.
fn limits(
    values: &Values,
    per: kit_money::Money,
    day: kit_money::Money,
) -> Result<(i64, i64), Fault> {
    let ours = |m: kit_money::Money| m.currency().code() == values.currency;
    let (low, high) = (per.minor_units(), day.minor_units());
    if ours(per) && ours(day) && low >= 0 && high >= low {
        Ok((low, high))
    } else {
        Err(GeneralError::InvalidRequest {
            field: "limitPerDay",
        }
        .into())
    }
}

async fn assistant(
    tx: &mut kit_db::Tx<'_>,
    outlet: &str,
    party: &str,
) -> Result<AgentAssistant, Fault> {
    let (text,) = tx
        .optional::<AssistantJson>((outlet, party))
        .await?
        .ok_or(NOT_FOUND)?;
    read(&text)
}
