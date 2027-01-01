// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The second person: approval and refusal of an action (`OPS-032`).

use crate::action::{Kept, not_allowed};
use crate::fault::DAMAGED;
use crate::fault::Fault;
use crate::module::OpsModule;
use crate::once::Once;
use crate::peers::Peers;
use crate::queries::ReadPresence;
use crate::sensitive::row_of;
use crate::view::staff_of;
use crate::view::uuid;
use crate::{
    ApproveActionRequest, ApproveActionResponse, OpsError, RejectActionRequest,
    RejectActionResponse, op,
};
use kit_contract::Admitted;
use kit_contract::Principal;
use kit_db::Context;
use kit_db::RowId;
use kit_ids::PartyId;

const APPROVE: &str = "ops.ApproveAction";
const REJECT: &str = "ops.RejectAction";

pub(crate) type Stored = (
    RowId,
    String,
    String,
    String,
    i16,
    String,
    RowId,
    String,
    Option<String>,
    Vec<u8>,
    String,
);

pub(crate) fn kept(stored: Stored) -> Result<Kept, Fault> {
    let (id, action, subject, party, _, preparer, key, reason, change, mark, state) = stored;
    Ok(Kept {
        id,
        spec: row_of(&action).ok_or(DAMAGED)?,
        subject,
        party: PartyId::parse(&party).ok(),
        preparer,
        key: uuid(*key.as_bytes())?.to_string(),
        reason,
        change,
        mark,
        state,
    })
}

impl<P: Peers> OpsModule<P> {
    /// Assisted service from a view needs the recorded presence of the customer
    /// (`OPS-105`).
    pub(crate) async fn present(
        &self,
        context: &mut Context,
        principal: &Principal,
        action: &str,
        view: Option<RowId>,
    ) -> Result<(), Fault> {
        let Some(view) = view else {
            return Ok(());
        };
        if !self.peers.needs_presence(principal, action) {
            return Ok(());
        }
        let found = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReadPresence>((view,)).await?) })
            })
            .await?;
        found
            .map(|_| ())
            .ok_or(Fault::Own(OpsError::CustomerNotPresent))
    }

    pub(crate) async fn approve(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ApproveAction>,
        request: ApproveActionRequest,
    ) -> Result<ApproveActionResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        once.check(&self.boundaries, context, APPROVE).await?;
        self.role(principal, person).await?;
        let kept = self.by_id(context, &request.action_id).await?;
        let role = self.role_among(principal, person, kept.spec.2).await?;
        let entry = self
            .entry(principal, APPROVE, Some(&role))
            .reason(request.reason.as_str())
            .party(kept.party)
            .subject(&kept.subject);
        let second = principal
            .evidence()
            .signed()
            .and_then(kit_contract::Signed::second);
        let maker = kept.preparer == person.to_string();
        if maker || second == Some(person) {
            self.log(context, entry.refused("WLT-2511")).await?;
            return Err(Fault::Own(OpsError::OwnDecision));
        }
        if !kept.spec.2.contains(&role.as_str()) || kept.spec.3 < 2 {
            self.log(context, entry.refused("WLT-0005")).await?;
            return Err(not_allowed());
        }
        if kept.change != Some(request.change_id.to_string()) {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        self.still_open(context, principal, person, kept.party, kept.spec.3, &entry)
            .await?;
        self.mark(context, APPROVE, once).await?;
        self.unchanged(context, principal, &kept).await?;
        let done = self
            .execute(context, principal, &kept, Some(person), None, APPROVE)
            .await?;
        Ok(ApproveActionResponse {
            action_id: request.action_id,
            done,
        })
    }

    pub(crate) async fn reject(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::RejectAction>,
        request: RejectActionRequest,
    ) -> Result<RejectActionResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        once.check(&self.boundaries, context, REJECT).await?;
        self.role(principal, person).await?;
        let kept = self.by_id(context, &request.action_id).await?;
        let role = self.role_among(principal, person, kept.spec.2).await?;
        if !kept.spec.2.contains(&role.as_str()) {
            return Err(not_allowed());
        }
        let entry = self
            .entry(principal, REJECT, Some(&role))
            .reason(request.reason.as_str())
            .party(kept.party)
            .subject(&kept.subject);
        self.mark(context, REJECT, once).await?;
        let moved = self
            .shift(context, &kept, "prepared", "rejected", None, None, entry)
            .await?;
        // Another call may have rejected it between the read and the write.
        if !moved && self.by_id(context, &request.action_id).await?.state != "rejected" {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        if let Some(change) = &kept.change {
            self.peers.end_change(principal, change).await?;
        }
        Ok(RejectActionResponse {
            action_id: request.action_id,
        })
    }
}
