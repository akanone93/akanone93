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
use crate::goals::load;
use crate::ports::{MoveKind, Outside, Transfer, WalletRole};
use crate::queries::{NetSaved, NoteEntry, ReachGoal};
use crate::tell::{SavingsEvent, tell, whose};
use crate::{
    PrepareContributionResponse, PrepareWithdrawalResponse, SavingsGoalReached, SavingsModule,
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

/// A contribution or withdrawal that is about to be submitted.
#[derive(Clone, Copy, Debug)]
pub struct AtSubmission {
    /// The goal.
    pub goal: SavingsId,
    /// The person who submits.
    pub actor: PartyId,
    /// The wallet that pays a contribution or receives a withdrawal.
    pub wallet: WalletId,
    /// The amount.
    pub amount: Money,
    /// Money leaves the goal.
    pub out: bool,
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
        let (kind, from, to) = self.wanted(ctx, party, wanted).await?;
        let amount = wanted.amount;
        let zero = Money::new(amount.currency(), 0);
        let transfer = Transfer {
            key: once.request_key(),
            kind,
            from: Some(from),
            to: Some(to),
            object: wanted.goal,
            group: None,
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

    /// What a movement of money into or out of a goal would be, checked as things stand.
    async fn wanted(
        &self,
        ctx: &mut Context,
        party: PartyId,
        wanted: Wanted,
    ) -> Result<(MoveKind, WalletId, WalletId), Fault> {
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
        Ok(if wanted.out {
            (MoveKind::Withdrawal, pot, wanted.wallet)
        } else {
            (MoveKind::Contribution, wanted.wallet, pot)
        })
    }

    /// Whether a quoted contribution or withdrawal still holds. `movement` asks at the
    /// submission: the goal is open and not locked, the person may still change it, and the
    /// amount is there. A quote made before a new lock or a handover does not pass.
    ///
    /// # Errors
    /// `WLT-0004` for a goal or wallet that is not the person's, `WLT-2001` for a lock,
    /// otherwise the general refusal; never a yes without an answer.
    pub async fn goal_movement_holds(
        &self,
        ctx: &mut Context,
        ask: AtSubmission,
    ) -> Result<(), kit_contract::Refusal<crate::SavingsError>> {
        let check = async {
            let wanted = Wanted {
                goal: ask.goal,
                wallet: ask.wallet,
                amount: ask.amount,
                out: ask.out,
            };
            let (_, from, _) = self.wanted(ctx, ask.actor, wanted).await?;
            if self.facts(from).await?.available.minor_units() < ask.amount.minor_units() {
                return Err(GeneralError::NotAllowed.into());
            }
            Ok::<_, Fault>(())
        };
        check.await.map_err(crate::fault::refusal)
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
}

/// Moves a goal between `open` and `reached` and tells once that the target is reached.
async fn reach(tx: &mut Tx<'_>, goal: SavingsId, balance: i64) -> Result<(), Fault> {
    let told = tx.optional::<ReachGoal>((rid!(goal), balance)).await?;
    if let Some((target,)) = told {
        let row = load(tx, rid!(goal)).await?;
        let reached = SavingsGoalReached {
            party_ids: whose(tx, rid!(goal)).await?,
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
