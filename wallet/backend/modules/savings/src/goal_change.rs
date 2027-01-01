// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A goal is changed, opened in an emergency, handed over and closed (`SAV-010`, `SAV-011`,
//! `SAV-012`, `SAV-067`). Nothing outside is asked inside a transaction.

use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, SavingsId};
use kit_money::Money;

use crate::common::{Once, rid};
use crate::fault::{Fault, NOT_FOUND};
use crate::goals::load;
use crate::ports::Outside;
use crate::posting::Span;
use crate::queries::{
    AskExit, ChangeGoal, CloseGoal as CloseRow, EndRules, HandOver, HoldsGoal, TakeBackExit,
};
use crate::tell::{SavingsEvent, tell, whose};
use crate::{
    CancelEmergencyExitResponse, RequestEmergencyExitResponse, SavingsError, SavingsExitRequested,
    SavingsGoal, SavingsModule, UpdateGoalRequest, UpdateGoalResponse,
};

impl<O: Outside> SavingsModule<O> {
    /// Changes a goal. Rights and balance are asked first; the database checks the person,
    /// the state and the lock again.
    pub(crate) async fn update_goal_flow(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        request: UpdateGoalRequest,
    ) -> Result<UpdateGoalResponse, Fault> {
        let goal = self.mine(ctx, request.goal_id, party).await?;
        if goal.state == "closed" {
            return Err(NOT_FOUND);
        }
        let money = |m: Option<Money>| match m {
            Some(m) if m.currency().code() != goal.currency || m.minor_units() < 0 => {
                Err(Fault::General(GeneralError::NotAllowed))
            }
            m => Ok(m.map(Money::minor_units)),
        };
        let (target, floor) = (money(request.target)?, money(request.floor)?);
        let balance = self.facts(goal.pot()?).await?.booked;
        self.boundaries.step_boundary(Boundary::new(
            "UpdateGoal",
            "change_goal",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.UpdateGoal"), |tx| {
            let request = request.clone();
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let id = rid!(request.goal_id);
                let held = tx.optional::<HoldsGoal>((id, rid!(party))).await?;
                if held != Some((true,)) {
                    return Err(NOT_FOUND);
                }
                let target_date = request.target_date.map(|d| d.to_string());
                let lock = request.lock_until.map(|d| d.to_string());
                let picture = request.picture_code.as_ref();
                let found = tx
                    .optional::<ChangeGoal>((
                        id,
                        request.name_ref.map(|n| rid!(n)),
                        picture.map(kit_contract::Code::as_str),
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
                let row = load(tx, id).await?;
                let answer = UpdateGoalResponse {
                    goal: self.shown_with(&row, balance)?,
                };
                once.keep(tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    /// Asks for the emergency way out; a request that stands is not moved (`SAV-011`).
    pub(crate) async fn request_exit_flow(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        goal: SavingsId,
    ) -> Result<SavingsGoal, Fault> {
        let found = self.mine(ctx, goal, party).await?;
        let balance = self.facts(found.pot()?).await?.booked;
        let hours = i64::from(self.outside.settings().exit_delay_hours);
        self.boundaries.step_boundary(Boundary::new(
            "RequestEmergencyExit",
            "ask_exit",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.RequestEmergencyExit"), |tx| {
            Box::pin(async move {
                if let Some(first) = once.first::<RequestEmergencyExitResponse>(tx).await? {
                    return Ok(first.goal);
                }
                let id = rid!(goal);
                let asked = tx.optional::<AskExit>((id, rid!(party), hours)).await?;
                let fresh = match asked {
                    Some((word,)) if word == "ASKED" => true,
                    Some((word,)) if word == "SAME" => false,
                    _ => return Err(NOT_FOUND),
                };
                let row = load(tx, id).await?;
                let shown = self.shown_with(&row, balance)?;
                if fresh {
                    let asked = SavingsExitRequested {
                        party_ids: whose(tx, id).await?,
                        goal_id: goal,
                        time: shown.exit_available_at.ok_or(Fault::Damaged)?,
                    };
                    tell(tx, goal, SavingsEvent::ExitRequested(asked)).await?;
                }
                once.keep(
                    tx,
                    &RequestEmergencyExitResponse {
                        goal: shown.clone(),
                    },
                )
                .await?;
                Ok(shown)
            })
        })
        .await
    }

    pub(crate) async fn cancel_exit_flow(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        goal: SavingsId,
    ) -> Result<SavingsGoal, Fault> {
        let found = self.mine(ctx, goal, party).await?;
        let balance = self.facts(found.pot()?).await?.booked;
        self.boundaries.step_boundary(Boundary::new(
            "CancelEmergencyExit",
            "take_back",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.CancelEmergencyExit"), |tx| {
            Box::pin(async move {
                if let Some(first) = once.first::<CancelEmergencyExitResponse>(tx).await? {
                    return Ok(first.goal);
                }
                let id = rid!(goal);
                let done = tx.optional::<TakeBackExit>((id, rid!(party))).await?;
                if done.is_none_or(|(word,)| word != "DONE") {
                    return Err(NOT_FOUND);
                }
                let row = load(tx, id).await?;
                let shown = self.shown_with(&row, balance)?;
                once.keep(
                    tx,
                    &CancelEmergencyExitResponse {
                        goal: shown.clone(),
                    },
                )
                .await?;
                Ok(shown)
            })
        })
        .await
    }

    /// The holder of goals is of full age (`SAV-067`): control moves to the holder. A second
    /// delivery has no effect.
    ///
    /// # Errors
    /// The general refusal if the database cannot answer, and the event is delivered again.
    pub async fn holder_of_age(
        &self,
        ctx: &mut Context,
        holder: PartyId,
    ) -> Result<(), kit_contract::Refusal<SavingsError>> {
        self.boundaries.step_boundary(Boundary::new(
            "HolderOfAge",
            "hand_over",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.HolderOfAge"), |tx| {
            Box::pin(async move {
                tx.optional::<HandOver>((rid!(holder),)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(crate::fault::refusal)?;
        self.drop_mandates(ctx).await.map_err(crate::fault::refusal)
    }

    /// Closes an empty goal: the pot first, which `wallets` refuses with money in it.
    pub(crate) async fn close_goal_flow(
        &self,
        ctx: &mut Context,
        once: Option<&Once>,
        party: PartyId,
        goal: SavingsId,
    ) -> Result<SavingsGoal, Fault> {
        let found = self.mine(ctx, goal, party).await?;
        if found.state != "closed" {
            let pot = found.pot()?;
            let yesterday = self
                .outside
                .today()
                .yesterday()
                .map_err(|_| Fault::Damaged)?;
            let span = Span {
                only: Some(rid!(goal)),
                again_from: None,
                through: yesterday,
            };
            let period = format!("close:{yesterday}");
            self.post_span(ctx, span, &period).await?;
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
        let closed = ctx
            .transaction_boxed(Cause::operation("savings.CloseGoal"), |tx| {
                Box::pin(async move {
                    let repeated = match once {
                        Some(once) => once.first::<crate::CloseGoalResponse>(tx).await?.is_some(),
                        None => false,
                    };
                    if !repeated {
                        tx.run::<CloseRow>((rid!(goal),)).await?;
                        tx.optional::<EndRules>((rid!(goal), None)).await?;
                        let row = load(tx, rid!(goal)).await?;
                        let shown = self.shown_with(&row, row.money(0)?)?;
                        if let Some(once) = once {
                            once.keep(tx, &crate::CloseGoalResponse { goal: shown })
                                .await?;
                        }
                    }
                    let row = load(tx, rid!(goal)).await?;
                    self.shown_with(&row, row.money(0)?)
                })
            })
            .await?;
        self.drop_mandates(ctx).await?;
        Ok(closed)
    }
}
