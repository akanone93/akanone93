// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the operator menu of an outlet asks beside the operations (AGT-122). No operation of
//! the interface carries it, so the USSD program calls it after the PIN check.

use kit_contract::{Channel, Principal, Refusal};
use kit_db::{At, Context};
use kit_ids::OutletId;

use crate::core::{person, read_id};
use crate::fault::{DAMAGED, Fault};
use crate::queries::RecentServices;
use crate::{AgentError, AgentModule, Kind, Outside};

/// A service at an outlet, without anything about the customer.
#[derive(Debug)]
pub struct RecentService {
    /// Cash in or cash out.
    pub kind: Kind,
    /// Whether it went through.
    pub completed: bool,
    /// The amount.
    pub amount: kit_money::Money,
    /// The reference, where money moved.
    pub reference: Option<kit_ids::MovementId>,
}

impl<O: Outside> AgentModule<O> {
    /// The last `agent.ussdHistory` services of an outlet, newest first. Only on USSD from the
    /// registered number. The agent sees all of the outlet; an assistant on duty sees own ones.
    ///
    /// # Errors
    /// `DeviceNotBound` from anywhere else, and where an answer does not come.
    pub async fn recent_services(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        outlet: OutletId,
    ) -> Result<Vec<RecentService>, Refusal<AgentError>> {
        let done = self.recent(ctx, principal, outlet).await;
        done.map_err(Refusal::from)
    }

    async fn recent(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        id: OutletId,
    ) -> Result<Vec<RecentService>, Fault> {
        if principal.channel() != Channel::Ussd {
            return Err(AgentError::DeviceNotBound.into());
        }
        let values = self.values().await?;
        let actor = person(principal)?.to_string();
        let (outlet, _) = self.outlet(ctx, id, &actor).await?;
        self.at_the_outlet(ctx, principal, &outlet, &values).await?;
        let (id, now) = (id.to_string(), At(self.clock.now()));
        let (offset, last) = (values.utc_offset_seconds, i64::from(values.ussd_history));
        let found = ctx
            .read_boxed(|tx| {
                let (id, actor) = (&id, &actor);
                Box::pin(async move {
                    let params = (id.as_str(), actor.as_str(), now, offset, last);
                    Ok::<_, Fault>(tx.all::<RecentServices>(params).await?)
                })
            })
            .await?;
        found
            .into_iter()
            .map(|(kind, state, currency, amount, movement)| {
                Ok(RecentService {
                    kind: match kind.as_str() {
                        "cash_in" => Kind::CashIn,
                        "cash_out" => Kind::CashOut,
                        "bill" => Kind::Bills,
                        "airtime" => Kind::Airtime,
                        "claim_transfer" => Kind::ClaimTransfer,
                        _ => return Err(DAMAGED),
                    },
                    completed: state == "completed",
                    amount: crate::core::money(&currency, amount)?,
                    reference: movement.map(|m| read_id(&m)).transpose()?,
                })
            })
            .collect()
    }
}
