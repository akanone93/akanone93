// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rules, approvers and substitutes reach the guard before they take effect (BUS-018). Where
//! the guard does not take them, the old version stays in force.

use kit_contract::{Admitted, KeptApproval};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use serde_json::Value;

use crate::access::{Acting, Touches, names_of};
use crate::module::said;
use crate::once::Once;
use crate::orders::parsed;
use crate::queries::Pending;
use crate::release::kept;
use crate::{BusinessModule, DecideChangeRequest, DecideChangeResponse, Fault, Taken, op};

/// A change that the guard must know of.
struct Waiting {
    account: String,
    hash: String,
    approvals: Vec<KeptApproval>,
}

fn waiting(value: &Value) -> Result<Waiting, Fault> {
    let proof = value.get("proof").filter(|proof| !proof.is_null());
    let approvals = match proof {
        Some(proof) => kept(&Value::Array(vec![proof.clone()]))?,
        None => Vec::new(),
    };
    Ok(Waiting {
        account: said(value, "account").to_owned(),
        hash: said(value, "hash").to_owned(),
        approvals,
    })
}

impl BusinessModule {
    async fn tell_guard(&self, change: &str, waiting: &Waiting) -> Result<bool, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.DecideChange",
            "apply",
            Moment::BeforeSending,
        ));
        let taken = self
            .others
            .register_rule(&waiting.account, change, &waiting.hash, &waiting.approvals)
            .await?;
        Ok(taken == Taken::Accepted)
    }

    /// Before the second administrator's approval is applied: only for a change that this
    /// approval would carry out, asked with the right to decide it.
    pub(crate) async fn register_decided(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideChange>,
        who: Acting,
        once: &Once,
        request: &DecideChangeRequest,
    ) -> Result<(), Fault> {
        let flow = "business.DecideChange";
        self.boundaries
            .step_boundary(Boundary::new(flow, "record_decision", Moment::BeforeChange));
        let change = request.change_id.to_string();
        let found = ctx
            .transaction_boxed(Cause::operation(flow), |tx| {
                let change = &change;
                Box::pin(async move {
                    if once.first::<DecideChangeResponse>(tx).await?.is_some() {
                        return Ok(None);
                    }
                    let names = names_of::<op::DecideChange>();
                    let member = self.require_in(tx, who, &names, Touches::default()).await?;
                    let params = (Some(&*member.account), &**change);
                    let row = tx.optional::<Pending>(params).await?;
                    Ok::<_, Fault>(row.and_then(|row| row.0))
                })
            })
            .await?;
        let Some(text) = found else {
            return Ok(());
        };
        let value = parsed(&text)?;
        // What the database will refuse is not told to anybody.
        let decides = said(&value, "proposer") != who.person.to_string()
            && said(&value, "hash") == request.content_hash.as_str()
            && value.get("waits").and_then(Value::as_bool) == Some(false);
        if !decides || said(&value, "kind") == "options" {
            return Ok(());
        }
        let mut waiting = waiting(&value)?;
        let approved = admitted.evidence().approval().ok_or(Fault::not_allowed())?;
        waiting.approvals.push(confirmed(who.person, approved)?);
        match self.tell_guard(&change, &waiting).await {
            Ok(true) => Ok(()),
            Ok(false) => {
                self.tell_untaken(ctx, &change, "guard_refused").await?;
                Err(Fault::not_allowed())
            }
            Err(fault) => {
                self.tell_untaken(ctx, &change, "guard_silent").await?;
                Err(fault)
            }
        }
    }

    /// The same for a change of a single owner whose time has come; whether it may apply.
    pub(crate) async fn register_change(
        &self,
        ctx: &mut Context,
        change: &str,
    ) -> Result<bool, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.work",
            "read_change",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("business.work"), |tx| {
                Box::pin(async move {
                    let params = (None::<&str>, change);
                    Ok::<_, Fault>(tx.optional::<Pending>(params).await?)
                })
            })
            .await?;
        let Some(text) = row.and_then(|row| row.0) else {
            return Ok(false);
        };
        let value = parsed(&text)?;
        if said(&value, "kind") == "options" {
            return Ok(true);
        }
        match self.tell_guard(change, &waiting(&value)?).await {
            Ok(true) => Ok(true),
            Ok(false) => {
                self.tell_untaken(ctx, change, "guard_refused").await?;
                Ok(false)
            }
            // No answer: it waits for the next run.
            Err(Fault::General(_)) => {
                self.tell_untaken(ctx, change, "guard_silent").await?;
                Ok(false)
            }
            Err(fault) => Err(fault),
        }
    }
}

/// The approval of a call, in the form in which it is kept and handed on.
pub(crate) fn confirmed(
    party: PartyId,
    approved: &kit_contract::Approved,
) -> Result<KeptApproval, Fault> {
    let one = serde_json::json!([{ "party": party.to_string(),
        "approval": approved.id().to_string(), "content": approved.content().as_str() }]);
    kept(&one)?
        .into_iter()
        .next()
        .ok_or(Fault::Damaged("approval"))
}
