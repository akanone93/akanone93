// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every operation shares: who asks, whether the person may, and what is told.

use kit_contract::{Evidence, Principal};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{OutletId, PartyId, StaffId, WalletId};
use kit_money::{Currency, Money};

use crate::fault::{DAMAGED, Fault, NOT_FOUND};
use crate::queries::{AddPreparer, AgentOf, OutletFacts, OutletJson, RecordJson, ToldAgent};
use crate::{
    AgentError, AgentEvent, AgentLocation, AgentModule, AgentStatusChanged, Outside, Values,
};

kit_events::published!(AgentEvent: source = "agents", module = crate::Storage, subscribers = [
    "messages" => [
        "agent.registered.v1",
        "agent.statusChanged.v1",
        "agent.rebalanceRequested.v1",
        "agent.cashHandoverQuestioned.v1",
        "agent.floatLow.v1",
        "agent.commissionPaid.v1",
        "agent.cardHandedOut.v1",
    ],
]);

/// Reads an ID that the database holds.
pub(crate) fn read_id<T: core::str::FromStr>(text: &str) -> Result<T, Fault> {
    text.parse().map_err(|_| DAMAGED)
}

/// Reads a record that the database has written as the interface does.
pub(crate) fn read<A: kit_contract::Wire>(text: &str) -> Result<A, Fault> {
    let value = serde_json::from_str(text).map_err(|_| DAMAGED)?;
    A::accept(value).map_err(|_| DAMAGED)
}

pub(crate) fn code(text: &str) -> Result<kit_contract::Code, Fault> {
    kit_contract::Code::parse(text).map_err(|_| DAMAGED)
}

pub(crate) fn money(currency: &str, minor: i64) -> Result<Money, Fault> {
    let currency = Currency::parse(currency).map_err(|_| DAMAGED)?;
    Ok(Money::new(currency, minor))
}

/// The signatures of the staff behind the request.
pub(crate) fn staff(principal: &Principal) -> Result<(StaffId, Option<StaffId>), Fault> {
    match principal.evidence() {
        Evidence::Staff(signed) => Ok((signed.staff(), signed.second())),
        _ => Err(GeneralError::NotAllowed.into()),
    }
}

/// Every member of staff behind the request, as the database lists them.
pub(crate) fn signers(principal: &Principal) -> Result<String, Fault> {
    let (first, second) = staff(principal)?;
    Ok(match second {
        Some(second) => format!("{first},{second}"),
        None => first.to_string(),
    })
}

/// Who of the staff takes part in the preparation of a record, or nobody (AGT-003).
pub(crate) fn preparer(principal: &Principal) -> Result<Option<String>, Fault> {
    match principal.party() {
        Some(_) => Ok(None),
        None => signers(principal).map(Some),
    }
}

/// Notes who of the staff prepared; whoever did so never approves the contract.
pub(crate) async fn prepared(tx: &mut Tx<'_>, row: i64, by: Option<&str>) -> Result<(), Fault> {
    if let Some(by) = by {
        tx.run::<AddPreparer>((row, by)).await?;
    }
    Ok(())
}

/// The person behind the request.
pub(crate) fn person(principal: &Principal) -> Result<PartyId, Fault> {
    principal
        .party()
        .ok_or_else(|| GeneralError::NotAllowed.into())
}

/// The record of an agent as the module needs it.
pub(crate) struct Agent {
    pub(crate) row: i64,
    pub(crate) party: PartyId,
    pub(crate) state: String,
    pub(crate) class: String,
    pub(crate) superior: Option<PartyId>,
}

/// What a person needs for an outlet.
#[derive(Clone, Copy)]
pub(crate) enum Need {
    /// Only the agent.
    Owner,
    /// The agent, or an assistant who holds this right.
    Right(&'static str),
}

/// An outlet and what the person who asks is to it.
pub(crate) struct Outlet {
    pub(crate) id: OutletId,
    pub(crate) row: i64,
    pub(crate) agent: PartyId,
    pub(crate) agent_state: String,
    pub(crate) state: String,
    pub(crate) class: String,
    pub(crate) float: Option<WalletId>,
    pub(crate) location: String,
    pub(crate) lapsed: bool,
    pub(crate) ussd: Option<String>,
}

impl Outlet {
    pub(crate) fn place(&self) -> Result<(i64, i64), Fault> {
        let location: AgentLocation = read(&self.location)?;
        let latitude = crate::place::degrees(location.latitude.as_str(), 90);
        let longitude = crate::place::degrees(location.longitude.as_str(), 180);
        latitude.zip(longitude).ok_or(DAMAGED)
    }
}

impl<O: Outside> AgentModule<O> {
    /// The settings, only where each lies within its bounds.
    pub(crate) async fn values(&self) -> Result<Values, Fault> {
        let values = self.outside.values().await?;
        if values.within_bounds() {
            Ok(values)
        } else {
            Err(DAMAGED)
        }
    }

    /// The agent record of a party; nothing where there is none.
    pub(crate) async fn agent(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Option<Agent>, Fault> {
        let text = party.to_string();
        let found = ctx
            .read_boxed(|tx| {
                let text = &text;
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<AgentOf>((text,)).await?) })
            })
            .await?;
        found
            .map(|(row, state, class, super_agent)| {
                let super_agent = super_agent.map(|s| read_id(&s)).transpose()?;
                Ok(Agent {
                    row,
                    party,
                    state,
                    class,
                    superior: super_agent,
                })
            })
            .transpose()
    }

    /// The outlet, for the agent or an assistant who holds the right, confirmed by
    /// `parties` (AGT-011). An outlet of somebody else does not exist.
    pub(crate) async fn outlet_for(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        id: OutletId,
        need: Need,
    ) -> Result<Outlet, Fault> {
        let actor = person(principal)?;
        let (outlet, rights) = self.outlet(ctx, id, &actor.to_string()).await?;
        let name = match need {
            Need::Owner => "manage",
            Need::Right(name) => name,
        };
        if outlet.agent != actor {
            let rights = rights.ok_or(NOT_FOUND)?;
            let held = rights.split(',').any(|held| held == name);
            if matches!(need, Need::Owner) || !held {
                return Err(AgentError::AssistantLimit.into());
            }
        }
        if !self.outside.has_right(actor, &id.to_string(), name).await? {
            return Err(NOT_FOUND);
        }
        Ok(outlet)
    }

    /// The outlet for a person of the staff, who is not the agent.
    pub(crate) async fn outlet_for_staff(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        id: OutletId,
    ) -> Result<Outlet, Fault> {
        let (outlet, _) = self.outlet(ctx, id, "").await?;
        self.not_own(principal, outlet.agent).await?;
        Ok(outlet)
    }

    /// Nobody of the staff decides on the own record.
    pub(crate) async fn not_own(&self, principal: &Principal, agent: PartyId) -> Result<(), Fault> {
        let (first, second) = staff(principal)?;
        for signer in core::iter::once(first).chain(second) {
            if self.outside.own_record(signer, agent).await? {
                return Err(GeneralError::NotAllowed.into());
            }
        }
        Ok(())
    }

    pub(crate) async fn outlet(
        &self,
        ctx: &mut Context,
        id: OutletId,
        actor: &str,
    ) -> Result<(Outlet, Option<String>), Fault> {
        let text = id.to_string();
        let found = ctx
            .read_boxed(|tx| {
                let text = &text;
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<OutletFacts>((text, actor)).await?) },
                )
            })
            .await?;
        let (row, agent, agent_state, state, class, rights, float, location, lapsed, ussd) =
            found.ok_or(NOT_FOUND)?;
        let agent = read_id(&agent)?;
        let float = float.map(|w| read_id(&w)).transpose()?;
        let outlet = Outlet {
            id,
            row,
            agent,
            agent_state,
            state,
            class,
            float,
            location,
            lapsed,
            ussd,
        };
        Ok((outlet, rights))
    }
}

pub(crate) async fn record<A: kit_contract::Wire>(tx: &mut Tx<'_>, row: i64) -> Result<A, Fault> {
    let (text,) = tx.optional::<RecordJson>((row,)).await?.ok_or(DAMAGED)?;
    read(&text)
}

pub(crate) async fn outlet_record<A: kit_contract::Wire>(
    tx: &mut Tx<'_>,
    id: &str,
) -> Result<A, Fault> {
    let (text,) = tx.optional::<OutletJson>((id,)).await?.ok_or(NOT_FOUND)?;
    read(&text)
}

/// Writes an event in the transaction of its change.
pub(crate) async fn tell(tx: &mut Tx<'_>, subject: &str, event: AgentEvent) -> Result<(), Fault> {
    kit_events::write(tx, subject, &event).await?;
    Ok(())
}

/// The agent of an agent or outlet, and the one above: who is told.
pub(crate) async fn agent_of(
    tx: &mut Tx<'_>,
    id: &str,
) -> Result<(PartyId, Option<PartyId>), Fault> {
    let (agent, above) = tx.optional::<ToldAgent>((id,)).await?.ok_or(DAMAGED)?;
    Ok((read_id(&agent)?, above.as_deref().map(read_id).transpose()?))
}

pub(crate) async fn changed_state(
    tx: &mut Tx<'_>,
    id: &str,
    old: &str,
    new: &str,
    reason: &str,
) -> Result<(), Fault> {
    let event = AgentStatusChanged {
        id: kit_contract::EntityRef::parse(id).map_err(|_| DAMAGED)?,
        old_state: code(old)?,
        new_state: code(new)?,
        reason_code: code(reason)?,
        agent_id: agent_of(tx, id).await?.0,
    };
    tell(tx, id, AgentEvent::StatusChanged(event)).await
}

/// The one purpose for which this module reads personal text: to store it.
pub(crate) struct Use;

impl kit_class::Purpose for Use {
    fn name(&self) -> &'static str {
        "agent_outlet"
    }
}

pub(crate) fn agent_state(state: &str) -> Result<crate::AgentState, Fault> {
    read(&format!("\"AGENT_STATE_{}\"", state.to_uppercase()))
}

pub(crate) fn outlet_state(state: &str) -> Result<crate::AgentOutletState, Fault> {
    read(&format!("\"AGENT_OUTLET_STATE_{}\"", state.to_uppercase()))
}
