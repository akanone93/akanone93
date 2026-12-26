// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module as a `ClosureParticipant` (`SAV-068`): what a person still has here, and the end
//! of what can end. Closing moves no money, so a goal with money stays.

use core::time::Duration;

use kit_contract::shared::closure::{
    self, CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, Obligation,
};
use kit_contract::{Admitted, DbStore, Halt, NoError, Refusal};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, SavingsGroupId, SavingsId};
use serde::Deserialize;
use serde_json::json;

use crate::common::{id, rid, row};
use crate::fault::Fault;
use crate::goals::Goal;
use crate::group_view::accepted;
use crate::insurance_row::{Policy, change, rows};
use crate::ports::Outside;
use crate::queries::{EndRenewal, EndRules, GoalsOf, HeldOf, PoliciesOf};
use crate::{SavingsError, SavingsModule};

/// The rows of one read.
const BATCH: i64 = 500;

#[derive(Deserialize)]
struct Held {
    kind: String,
    id: String,
}

fn obligation(kind: &str, reference: Option<String>, action: &str) -> Result<Obligation, Fault> {
    let mut value = json!({"kind": format!("OBLIGATION_KIND_{kind}"), "action": action});
    if let (Some(reference), Some(map)) = (reference, value.as_object_mut()) {
        map.insert("reference".to_owned(), reference.into());
    }
    accepted(value)
}

impl<O: Outside> SavingsModule<O> {
    /// The goals of this person that are not closed; those of a ward are the ward's.
    async fn goals_left(&self, ctx: &mut Context, party: PartyId) -> Result<Vec<Goal>, Fault> {
        let mut left = Vec::new();
        let mut after = None;
        loop {
            let found: Vec<Goal> = rows!(ctx, GoalsOf, (rid!(party), after, BATCH))?;
            let Some(last) = found.last() else { break };
            after = Some(rid!(last.id()?));
            for goal in found {
                if goal.state != "closed" && goal.owner()? == party {
                    left.push(goal);
                }
            }
        }
        Ok(left)
    }

    async fn obligations(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<ListObligationsResponse, Fault> {
        let mut obligations = Vec::new();
        for goal in self.goals_left(ctx, party).await? {
            if self.facts(goal.pot()?).await?.booked.minor_units() != 0 {
                let id = Some(goal.id()?.to_string());
                obligations.push(obligation("BALANCE", id, "savings.PrepareWithdrawal")?);
            }
        }
        let held: Vec<Held> = rows!(ctx, HeldOf, (rid!(party),))?;
        for h in held {
            obligations.push(match h.kind.as_str() {
                "deposit" => {
                    let id = id!(SavingsId, &h.id)?.to_string();
                    obligation("BALANCE", Some(id), "savings.CloseDeposit")?
                }
                "group" => {
                    let id = id!(SavingsGroupId, &h.id)?.to_string();
                    obligation("GROUP", Some(id), "savings.LeaveGroup")?
                }
                "policy" => {
                    let id = id!(SavingsId, &h.id)?.to_string();
                    obligation("OTHER", Some(id), "savings.CancelPolicy")?
                }
                "claim" => obligation("OTHER", None, "savings.GetClaim")?,
                _ => return Err(Fault::Damaged),
            });
        }
        Ok(ListObligationsResponse { obligations })
    }

    /// Ends every rule of a goal for good.
    async fn end_rules_of(&self, ctx: &mut Context, goal: SavingsId) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "ClosureParticipant.Close",
            "end_rules",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.Close"), |tx| {
            Box::pin(async move {
                tx.optional::<EndRules>((rid!(goal), None)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Ends rules, closes empty goals and ends renewal. A repeat finds nothing left.
    async fn end_person(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        for goal in self.goals_left(ctx, party).await? {
            let id = goal.id()?;
            self.end_rules_of(ctx, id).await?;
            match self.close_goal_flow(ctx, None, party, id).await {
                Ok(_) | Err(Fault::Own(SavingsError::GoalNotEmpty)) => {}
                Err(other) => return Err(other),
            }
        }
        self.drop_mandates(ctx).await?;
        let mut after = None;
        loop {
            let found: Vec<Policy> = rows!(ctx, PoliciesOf, (rid!(party), after, BATCH))?;
            let Some(last) = found.last() else { break };
            after = row(&last.id);
            for p in found.iter().filter(|p| p.mandate_id.is_some()) {
                change!(self, ctx, EndRenewal, "end_renewal", json!({"id": p.id}))?;
            }
        }
        self.retire_policy_mandates(ctx).await
    }
}

#[expect(clippy::needless_pass_by_value, reason = "handed to `map_err`")]
fn closing(fault: Fault) -> Refusal<NoError> {
    match fault {
        Fault::General(error) => error.into(),
        Fault::Db | Fault::Unanswered | Fault::Pending(_) => GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        }
        .into(),
        Fault::Own(_) | Fault::Damaged => GeneralError::StoppedForSafety.into(),
    }
}

impl<O: Outside> ClosureParticipant for SavingsModule<O> {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let found = self.obligations(ctx, request.party_id).await;
        found.map_err(closing)
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let done = self.end_person(ctx, request.party_id).await;
        done.map_err(|fault| Halt::from(closing(fault)))?;
        Ok(CloseResponse {})
    }
}
