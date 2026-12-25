// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A goal is changed and closed (`SAV-010`, `SAV-012`).

use kit_contract::Admitted;
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, SavingsId};
use kit_money::Money;

use crate::common::{Once, person, rid};
use crate::fault::{Fault, NOT_FOUND};
use crate::goals::load;
use crate::ports::Outside;
use crate::queries::{ChangeGoal, CloseGoal as CloseRow};
use crate::{SavingsError, SavingsGoal, SavingsModule, UpdateGoalRequest, op};

impl<O: Outside> SavingsModule<O> {
    /// Changes a goal; the database refuses a shorter lock and a changed closed goal.
    pub(crate) async fn update_goal_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::UpdateGoal>,
        request: UpdateGoalRequest,
    ) -> Result<SavingsGoal, Fault> {
        let party = person(admitted)?;
        let goal = load(tx, rid!(request.goal_id)).await?;
        let guardian = goal.controller()?;
        if guardian.unwrap_or(goal.owner()?) != party || goal.state == "closed" {
            return Err(NOT_FOUND);
        }
        if guardian.is_some() && !self.outside.may_act(party, goal.owner()?).await? {
            return Err(NOT_FOUND);
        }
        let money = |m: Option<Money>| match m {
            Some(m) if m.currency().code() != goal.currency || m.minor_units() < 0 => {
                Err(Fault::General(GeneralError::NotAllowed))
            }
            m => Ok(m.map(Money::minor_units)),
        };
        let target = money(request.target)?;
        let floor = money(request.floor)?;
        let name = request.name_ref.map(|n| rid!(n));
        let target_date = request.target_date.map(|d| d.to_string());
        let lock = request.lock_until.map(|d| d.to_string());
        let found = tx
            .optional::<ChangeGoal>((
                rid!(request.goal_id),
                name,
                request
                    .picture_code
                    .as_ref()
                    .map(kit_contract::Code::as_str),
                target,
                floor,
                target_date.as_deref(),
                lock.as_deref(),
                request.lock_until_target,
            ))
            .await?;
        match found {
            Some((word,)) if word == "DONE" => {}
            Some((word,)) if word == "LOCK" => return Err(SavingsError::GoalLocked.into()),
            _ => return Err(Fault::Damaged),
        }
        let changed = load(tx, rid!(request.goal_id)).await?;
        let pot = self.facts(changed.pot()?).await?;
        self.shown_with(&changed, pot.booked)
    }

    /// Closes an empty goal: the pot first, which `wallets` refuses with money in it.
    pub(crate) async fn close_goal_flow(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        goal: SavingsId,
    ) -> Result<SavingsGoal, Fault> {
        let found = self.mine(ctx, goal, party).await?;
        if found.state != "closed" {
            let pot = found.pot()?;
            if self.facts(pot).await?.booked.minor_units() != 0 {
                return Err(SavingsError::GoalNotEmpty.into());
            }
            self.boundaries.step_boundary(Boundary::new(
                "CloseGoal",
                "close_pot",
                Moment::BeforeSending,
            ));
            let closed = self.outside.close_pot(pot).await;
            if !closed.map_err(|_| Fault::Pending(goal))? {
                return Err(SavingsError::GoalNotEmpty.into());
            }
            self.boundaries.step_boundary(Boundary::new(
                "CloseGoal",
                "close_pot",
                Moment::BeforeStoring,
            ));
        }
        self.boundaries.step_boundary(Boundary::new(
            "CloseGoal",
            "close_goal",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.CloseGoal"), |tx| {
            Box::pin(async move {
                if once.first::<crate::CloseGoalResponse>(tx).await?.is_none() {
                    tx.run::<CloseRow>((rid!(goal),)).await?;
                    let row = load(tx, rid!(goal)).await?;
                    let shown = self.shown_with(&row, row.money(0)?)?;
                    once.keep(tx, &crate::CloseGoalResponse { goal: shown })
                        .await?;
                }
                let row = load(tx, rid!(goal)).await?;
                self.shown_with(&row, row.money(0)?)
            })
        })
        .await
    }
}
