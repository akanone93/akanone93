// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What happens to a closing without a request: restrictions, the second check, and the steps
//! of the end. Everything is saved before it is asked, so a stopped program asks again.

use kit_contract::Module;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{CaseId, Instant};

use crate::app::instant;
use crate::closing::{Closure, lock_closure};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::ports::{EndStep, Notice, Pack, Ports, Silent};
use crate::queries::{
    AddClosureSteps, AskRestriction, AskStep, DoneStep, DueClosures, EndReviews, ListClosureSteps,
    NoteSilent, TryClosure,
};
use crate::{OnboardingClosureState as State, OnboardingInitiator, tell};

/// Closings taken in one round.
const PAGE: i64 = 100;

const STEPS: [EndStep; 6] = [
    EndStep::Wallets,
    EndStep::Cards,
    EndStep::Others,
    EndStep::Sessions,
    EndStep::Party,
    EndStep::Deletion,
];

/// The steps before which the obligations are asked for once more: they end what holds money.
const HOLDING: [EndStep; 3] = [EndStep::Wallets, EndStep::Cards, EndStep::Others];

const CAUSE: &str = "onboarding.Closing";

impl<P: Ports> OnboardingModule<P> {
    /// One round over the closings that have something to do.
    pub(crate) async fn closures_due(&self, ctx: &mut Context, pack: &Pack) -> Result<(), Fault> {
        let due = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<DueClosures>((PAGE,)).await?) })
            })
            .await?;
        let mut first = Ok(());
        for (id,) in due {
            let done = match CaseId::from_bytes(*id.as_bytes()) {
                Ok(id) => self.advance_closure(ctx, pack, id).await,
                Err(_) => Err(Fault::Damaged("closure")),
            };
            first = first.and(done);
        }
        first
    }

    /// Carries one closing as far as the answers allow.
    pub(crate) async fn advance_closure(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: CaseId,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "advance_closure 1",
            Moment::BeforeChange,
        ));
        let closure = ctx
            .transaction_boxed(Cause::job(CAUSE), |tx| {
                Box::pin(async move {
                    tx.run::<TryClosure>((RowId::new(id.to_bytes()),)).await?;
                    lock_closure(tx, id).await
                })
            })
            .await?;
        let Some(closure) = closure else {
            return Ok(());
        };
        match closure.state {
            State::Waiting => self.waiting(ctx, pack, closure).await,
            State::Cancelled if !closure.finished => self.lift(ctx, pack, &closure).await,
            State::Cancelled => Ok(()),
            State::Closing | State::Closed => self.finish_closure(ctx, pack, id).await,
        }
    }

    /// Restricts while a customer waits; at the end of the period checks again (`ONB-072`,
    /// `ONB-074`, `ONB-075`).
    async fn waiting(&self, ctx: &mut Context, pack: &Pack, closure: Closure) -> Result<(), Fault> {
        let customer = closure.initiator == OnboardingInitiator::Customer;
        if !closure.due && (!customer || closure.restricted) {
            return Ok(());
        }
        // Nothing may come in between the check and the close.
        if !self.restrict(ctx, &closure).await? || !closure.due {
            return Ok(());
        }
        let clear = match self.ports.obligations(closure.party).await {
            Ok(found) => {
                self.note_silent(ctx, pack, closure.id, &[]).await?;
                found.is_empty()
            }
            // Silence closes nothing, and it is no obligation either: a customer's request is
            // asked about again in the next round.
            Err(Silent(modules)) => {
                self.note_silent(ctx, pack, closure.id, &modules).await?;
                if customer {
                    return Ok(());
                }
                false
            }
        };
        if !clear {
            return self.blocked(ctx, pack, closure.id).await;
        }
        let id = closure.id;
        let mut keys = [RowId::new([0; 16]); STEPS.len()];
        for key in &mut keys {
            let mut bytes = [0_u8; 16];
            self.random.fill(&mut bytes);
            *key = RowId::new(bytes);
        }
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "waiting 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(CAUSE), |tx| {
            Box::pin(async move {
                let Some(mut closure) = lock_closure(tx, id).await? else {
                    return Ok::<_, Fault>(());
                };
                if closure.state == State::Waiting && closure.due && closure.restricted {
                    closure.state = State::Closing;
                    closure.held = false;
                    closure.save(tx, None).await?;
                    tx.run::<AddClosureSteps>((closure.row(), &keys)).await?;
                }
                Ok(())
            })
        })
        .await?;
        self.finish_closure(ctx, pack, id).await
    }

    /// Whether every participant has answered that nothing is open.
    async fn clear_of(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        closure: &Closure,
    ) -> Result<bool, Fault> {
        match self.ports.obligations(closure.party).await {
            Ok(found) => Ok(found.is_empty()),
            Err(Silent(modules)) => {
                self.note_silent(ctx, pack, closure.id, &modules).await?;
                Ok(false)
            }
        }
    }

    /// Keeps which modules are silent. Each one is told to staff once, `flow.staffAfter` after
    /// the closing began; the closing stays open (`ONB-081`).
    async fn note_silent(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: CaseId,
        modules: &[Module],
    ) -> Result<(), Fault> {
        let mut names: Vec<String> = modules.iter().map(|m| m.name().to_owned()).collect();
        names.sort_unstable();
        names.dedup();
        let (names, after) = (&names, pack.settings.staff_after);
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "note_silent 1",
            Moment::BeforeChange,
        ));
        let late = ctx
            .transaction_boxed(Cause::job(CAUSE), |tx| {
                Box::pin(async move {
                    let Some(closure) = lock_closure(tx, id).await? else {
                        return Ok::<_, Fault>(Vec::new());
                    };
                    let row = closure.row();
                    let noted = tx.optional::<NoteSilent>((row, names, after)).await?;
                    Ok::<_, Fault>(noted.map_or_else(Vec::new, |(late,)| late))
                })
            })
            .await?;
        for module in late {
            self.ports.closure_silent(id, &module).await;
        }
        Ok(())
    }

    /// Asks for the restriction, and says whether it is on and the closing still goes on.
    async fn restrict(&self, ctx: &mut Context, closure: &Closure) -> Result<bool, Fault> {
        let (id, row) = (closure.id, closure.row());
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "restrict 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(CAUSE), |tx| {
            Box::pin(async move {
                tx.run::<AskRestriction>((row,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let done = self.ports.restrict(closure.party, id, true).await;
        if done.is_none() {
            return Ok(false);
        }
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "restrict 2",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(CAUSE), |tx| {
            Box::pin(async move {
                let Some(mut closure) = lock_closure(tx, id).await? else {
                    return Ok::<_, Fault>(false);
                };
                let goes_on = closure.state != State::Cancelled;
                // A restriction that arrives after a cancel is lifted once more.
                if goes_on {
                    closure.restricted = true;
                } else {
                    closure.finished = false;
                }
                closure.save(tx, None).await?;
                Ok(goes_on)
            })
        })
        .await
    }

    /// Lifts the restrictions of a cancelled closing. It is done for good only when no call
    /// that restricts can still be on its way.
    async fn lift(&self, ctx: &mut Context, pack: &Pack, closure: &Closure) -> Result<(), Fault> {
        let lifted = self.ports.restrict(closure.party, closure.id, false).await;
        let settled = closure
            .asked_ago
            .is_none_or(|ago| ago >= pack.settings.enquiry_interval);
        if lifted.is_none() || !settled {
            return Ok(());
        }
        let id = closure.id;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "lift 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(CAUSE), |tx| {
            Box::pin(async move {
                if let Some(mut closure) = lock_closure(tx, id).await?
                    && closure.state == State::Cancelled
                {
                    closure.finished = true;
                    closure.restricted = false;
                    closure.save(tx, None).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Something is open at the end: a customer's request is cancelled, the institution's
    /// waits and staff are alerted; both are told (`ONB-075`).
    async fn blocked(&self, ctx: &mut Context, pack: &Pack, id: CaseId) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "blocked 1",
            Moment::BeforeChange,
        ));
        let changed = ctx
            .transaction_boxed(Cause::job(CAUSE), |tx| {
                Box::pin(async move {
                    let Some(mut closure) = lock_closure(tx, id).await? else {
                        return Ok::<_, Fault>(None);
                    };
                    if closure.state != State::Waiting {
                        return Ok(None);
                    }
                    let first = !closure.held;
                    closure.held = true;
                    if closure.initiator == OnboardingInitiator::Customer {
                        closure.state = State::Cancelled;
                        closure.save(tx, None).await?;
                        tell::closure_cancelled(tx, &closure).await?;
                    } else {
                        closure.restricted = false;
                        closure.save(tx, None).await?;
                    }
                    Ok(Some((closure, first)))
                })
            })
            .await?;
        let Some((closure, first)) = changed else {
            return Ok(());
        };
        if first {
            self.ports.closure_held(id).await;
            let notice = Notice::ClosingHeld;
            self.ports.notify_party(closure.party, notice).await;
        }
        if closure.state == State::Cancelled {
            return self.lift(ctx, pack, &closure).await;
        }
        // The customer of an institution's closing must be able to settle; the next round
        // restricts again before it checks.
        self.ports.restrict(closure.party, id, false).await;
        Ok(())
    }

    async fn steps_left(
        &self,
        ctx: &mut Context,
        id: CaseId,
    ) -> Result<Option<(Closure, EndStep, RowId)>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "steps_left 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(CAUSE), |tx| {
            Box::pin(async move {
                let Some(mut closure) = lock_closure(tx, id).await? else {
                    return Ok::<_, Fault>(None);
                };
                let steps = tx.all::<ListClosureSteps>((closure.row(),)).await?;
                let next = steps.into_iter().find(|s| !s.2);
                let Some((word, key, _)) = next else {
                    if closure.state == State::Closed && !closure.finished {
                        closure.finished = true;
                        closure.save(tx, None).await?;
                    }
                    return Ok(None);
                };
                let step = STEPS.into_iter().find(|s| s.word() == word);
                Ok(Some((closure, step.ok_or(Fault::Damaged("step"))?, key)))
            })
        })
        .await
    }

    /// The steps of the end, one after another; the first that does not answer stops.
    async fn finish_closure(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: CaseId,
    ) -> Result<(), Fault> {
        while let Some((closure, step, key)) = self.steps_left(ctx, id).await? {
            if step == EndStep::Deletion && closure.state == State::Closing {
                self.set_closed(ctx, pack, id).await?;
                continue;
            }
            if HOLDING.contains(&step)
                && (!self.restrict(ctx, &closure).await?
                    || !self.clear_of(ctx, pack, &closure).await?)
            {
                return self.stuck(ctx, id).await;
            }
            if !self.ask_end(ctx, pack, &closure, step, key).await? {
                return Ok(());
            }
        }
        Ok(())
    }

    /// One step: saved, asked with its key, and marked done only on an answer.
    async fn ask_end(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        closure: &Closure,
        step: EndStep,
        key: RowId,
    ) -> Result<bool, Fault> {
        let (row, word) = (closure.row(), step.word());
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "ask_end 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(CAUSE), |tx| {
            Box::pin(async move {
                tx.run::<AskStep>((row, word)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let until: Option<Instant> = closure.history_until.map(instant).transpose()?;
        let key = *key.as_bytes();
        let answered = self
            .ports
            .end(step, closure.party, closure.id, key, until)
            .await;
        if let Err(Silent(modules)) = answered {
            self.note_silent(ctx, pack, closure.id, &modules).await?;
            return Ok(false);
        }
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "ask_end 2",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(CAUSE), |tx| {
            Box::pin(async move {
                tx.run::<DoneStep>((row, word)).await?;
                Ok::<_, Fault>(true)
            })
        })
        .await
    }

    /// Something appeared after the second check: nothing more is ended, staff are alerted.
    async fn stuck(&self, ctx: &mut Context, id: CaseId) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "stuck 1",
            Moment::BeforeChange,
        ));
        let first = ctx
            .transaction_boxed(Cause::job(CAUSE), |tx| {
                Box::pin(async move {
                    match lock_closure(tx, id).await? {
                        Some(mut closure) if !closure.held => {
                            closure.held = true;
                            closure.save(tx, None).await?;
                            Ok::<_, Fault>(true)
                        }
                        _ => Ok(false),
                    }
                })
            })
            .await?;
        if first {
            self.ports.closure_held(id).await;
        }
        Ok(())
    }

    /// Wallets, cards, sessions and party are done: `closed` and its event.
    async fn set_closed(&self, ctx: &mut Context, pack: &Pack, id: CaseId) -> Result<(), Fault> {
        let history = pack.settings.former_access;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing_run",
            "set_closed 1",
            Moment::BeforeChange,
        ));
        let party = ctx
            .transaction_boxed(Cause::job(CAUSE), |tx| {
                Box::pin(async move {
                    let Some(mut closure) = lock_closure(tx, id).await? else {
                        return Ok::<_, Fault>(None);
                    };
                    if closure.state != State::Closing {
                        return Ok(None);
                    }
                    closure.state = State::Closed;
                    closure.save(tx, Some(history)).await?;
                    tell::closed(tx, &closure).await?;
                    // Nobody reviews, reminds or lowers who has left.
                    let holder = closure.party.to_string();
                    tx.run::<EndReviews>((&holder,)).await?;
                    Ok(Some(closure.party))
                })
            })
            .await?;
        if let Some(party) = party {
            self.ports.notify_party(party, Notice::Closed).await;
        }
        Ok(())
    }
}
