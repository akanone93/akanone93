// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money of goals: quotes, completed movements and the emergency way out (`SAV-010..013`).
//! The module moves nothing: a balance changes only by a movement that has completed, once.

use jiff::ToSpan;
use kit_contract::Admitted;
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId, QuoteId, SavingsId, WalletId};
use kit_money::Money;

use crate::common::{Once, person, rid};
use crate::fault::{Fault, NOT_FOUND};
use crate::goals::{Goal, load};
use crate::ports::{MoveKind, Outside, Transfer, WalletRole};
use crate::queries::{CancelExit, NetSaved, NoteEntry, ReachGoal, RequestExit};
use crate::tell::{SavingsEvent, tell};
use crate::{
    PrepareContributionResponse, PrepareWithdrawalResponse, SavingsExitRequested, SavingsGoal,
    SavingsGoalReached, SavingsModule,
};

/// A completed movement that put money into a goal or took it out.
#[derive(Clone, Copy, Debug)]
pub struct GoalMovement {
    /// The movement.
    pub movement: MovementId,
    /// The goal.
    pub goal: SavingsId,
    /// The amount: positive into the goal, negative out of it.
    pub amount: Money,
}

/// What a person asks to have quoted.
#[derive(Clone, Copy)]
pub(crate) struct Wanted {
    pub(crate) goal: SavingsId,
    pub(crate) wallet: WalletId,
    pub(crate) amount: Money,
    pub(crate) out: bool,
}

impl<O: Outside> SavingsModule<O> {
    /// The quote of money into or out of a goal. A locked goal gives no way out.
    pub(crate) async fn quote_flow(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        wanted: Wanted,
    ) -> Result<(QuoteId, Money), Fault> {
        let goal = self.mine(ctx, wanted.goal, party).await?;
        if goal.state == "closed" {
            return Err(NOT_FOUND);
        }
        if wanted.out && goal.locked(self.outside.today())? {
            return Err(crate::SavingsError::GoalLocked.into());
        }
        let wallet = self.facts(wanted.wallet).await?;
        // Money goes out only to a wallet of the owner of the goal; money comes in also from
        // a wallet of the guardian who asks.
        let owner = goal.owner()?;
        let allowed = wallet.owner == owner || !wanted.out && wallet.owner == party;
        if !allowed || wallet.role != WalletRole::Own {
            return Err(NOT_FOUND);
        }
        let amount = wanted.amount;
        let fits = amount.currency().code() == goal.currency && amount.minor_units() > 0;
        if !fits || wallet.currency != amount.currency() {
            return Err(GeneralError::NotAllowed.into());
        }
        let pot = goal.pot()?;
        let (kind, from, to) = if wanted.out {
            (MoveKind::Withdrawal, pot, wanted.wallet)
        } else {
            (MoveKind::Contribution, wanted.wallet, pot)
        };
        let zero = Money::new(amount.currency(), 0);
        let transfer = Transfer {
            key: once.request_key(),
            kind,
            from: Some(from),
            to: Some(to),
            object: wanted.goal,
            amount,
            interest: zero,
            tax: zero,
        };
        self.boundaries.step_boundary(Boundary::new(
            "PrepareGoalMovement",
            "quote",
            Moment::BeforeSending,
        ));
        let quote = self.outside.quote(&transfer).await?;
        Ok((quote.ok_or(GeneralError::NotAllowed)?, amount))
    }

    /// Keeps the answer of a quote under its key; a second call returns the first one.
    pub(crate) async fn kept<A>(
        &self,
        ctx: &mut Context,
        once: &Once,
        answer: A,
    ) -> Result<A, Fault>
    where
        A: kit_contract::Wire + Clone + Send + Sync,
    {
        self.boundaries.step_boundary(Boundary::new(
            "Savings",
            "keep_answer",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.Keep"), |tx| {
            let answer = answer.clone();
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                once.keep(tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    /// The answer that a key has had already.
    pub(crate) async fn earlier<A: kit_contract::Wire + Send>(
        &self,
        ctx: &mut Context,
        once: &Once,
    ) -> Result<Option<A>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "Savings",
            "first_answer",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.Keep"), |tx| {
            Box::pin(async move { once.first(tx).await })
        })
        .await
    }

    /// Takes a completed movement over from `movement.completed`. A second delivery has no
    /// effect.
    ///
    /// # Errors
    /// `WLT-0004` for an unknown goal; otherwise the general refusal if the database or
    /// `wallets` cannot answer, and the event is delivered again.
    pub async fn goal_movement_completed(
        &self,
        ctx: &mut Context,
        done: GoalMovement,
    ) -> Result<(), kit_contract::Refusal<crate::SavingsError>> {
        self.take_movement(ctx, done)
            .await
            .map_err(crate::fault::refusal)
    }

    async fn take_movement(&self, ctx: &mut Context, done: GoalMovement) -> Result<(), Fault> {
        let goal = self.seen(ctx, done.goal).await?;
        if done.amount.currency().code() != goal.currency {
            return Err(Fault::Damaged);
        }
        let balance = self.facts(goal.pot()?).await?.booked.minor_units();
        let today = self.outside.today().to_string();
        self.boundaries
            .step_boundary(Boundary::new("GoalMovement", "note", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.GoalMovement"), |tx| {
            let today = &today;
            Box::pin(async move {
                let entry = (
                    rid!(done.movement),
                    rid!(done.goal),
                    done.amount.minor_units(),
                    today.as_str(),
                );
                tx.optional::<NoteEntry>(entry).await?;
                reach(tx, done.goal, balance).await
            })
        })
        .await
    }

    /// The net saving of the forecast window.
    pub(crate) async fn net_saved(&self, ctx: &mut Context, goal: SavingsId) -> Result<i64, Fault> {
        let days = i64::from(self.outside.settings().forecast_window_days);
        let since = self.outside.today().checked_sub(days.days());
        let since = since.map_err(|_| Fault::Damaged)?.to_string();
        let found = ctx
            .read_boxed(|rx| {
                let since = &since;
                Box::pin(async move {
                    let found = rx
                        .optional::<NetSaved>((rid!(goal), since.as_str()))
                        .await?;
                    Ok::<_, Fault>(found)
                })
            })
            .await?;
        found.map(|(net,)| net).ok_or(Fault::Damaged)
    }

    /// Asks for the emergency way out; a request that stands is not moved (`SAV-011`).
    pub(crate) async fn request_exit_flow(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        goal: SavingsId,
    ) -> Result<SavingsGoal, Fault> {
        self.changeable(tx, party, goal).await?;
        let hours = i64::from(self.outside.settings().exit_delay_hours);
        let fresh = tx.run::<RequestExit>((rid!(goal), hours)).await?;
        let row = load(tx, rid!(goal)).await?;
        let pot = self.facts(row.pot()?).await?;
        let shown = self.shown_with(&row, pot.booked)?;
        if fresh > 0 {
            let asked = SavingsExitRequested {
                goal_id: goal,
                time: shown.exit_available_at.ok_or(Fault::Damaged)?,
            };
            tell(tx, goal, SavingsEvent::ExitRequested(asked)).await?;
        }
        Ok(shown)
    }

    pub(crate) async fn cancel_exit_flow(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        goal: SavingsId,
    ) -> Result<SavingsGoal, Fault> {
        self.changeable(tx, party, goal).await?;
        tx.run::<CancelExit>((rid!(goal),)).await?;
        let row = load(tx, rid!(goal)).await?;
        let pot = self.facts(row.pot()?).await?;
        self.shown_with(&row, pot.booked)
    }

    async fn changeable(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        goal: SavingsId,
    ) -> Result<Goal, Fault> {
        let found = load(tx, rid!(goal)).await?;
        let guardian = found.controller()?;
        if guardian.unwrap_or(found.owner()?) != party || found.state == "closed" {
            return Err(NOT_FOUND);
        }
        if guardian.is_some() && !self.outside.may_act(party, found.owner()?).await? {
            return Err(NOT_FOUND);
        }
        Ok(found)
    }
}

/// Moves a goal between `open` and `reached` and tells once that the target is reached.
async fn reach(tx: &mut Tx<'_>, goal: SavingsId, balance: i64) -> Result<(), Fault> {
    let told = tx.optional::<ReachGoal>((rid!(goal), balance)).await?;
    if let Some((target,)) = told {
        let row = load(tx, rid!(goal)).await?;
        let reached = SavingsGoalReached {
            goal_id: goal,
            amount: row.money(target)?,
        };
        tell(tx, goal, SavingsEvent::GoalReached(reached)).await?;
    }
    Ok(())
}

pub(crate) fn contribution(quote: (QuoteId, Money)) -> PrepareContributionResponse {
    PrepareContributionResponse {
        quote_id: quote.0,
        amount: quote.1,
    }
}

pub(crate) fn withdrawal(quote: (QuoteId, Money)) -> PrepareWithdrawalResponse {
    PrepareWithdrawalResponse {
        quote_id: quote.0,
        amount: quote.1,
    }
}

/// The person of a quote, and its key.
pub(crate) fn asker<O: kit_contract::Declared>(
    admitted: &Admitted<O>,
    request: &O::Request,
) -> Result<(Once, PartyId), Fault> {
    Ok((Once::of(admitted, request)?, person(admitted)?))
}
