// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Carrying out a stored movement: checks in the order of MOV-013 and the limits before the
//! booking, state and event after it, all in one transaction (MOV-015). Between wallets no
//! hold is needed: the ledger takes the money from what is available when it posts. A refusal
//! rolls all of it back and is then recorded on its own, so that nothing is left behind.

use kit_contract::{Approved as Approval, KeptApproval};
use kit_db::{Cause, Context, ProofClass, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId};
use pricing_limits::{PricingFault, PricingRefusal, Reserved};

use crate::booking::Authority;
use crate::definitions::{Definition, definition_at};
use crate::engine::{CLAIM, CutOff, Fault, Receiver, held_first, outbound, row, wallet_of};
use crate::events_out::{publish, publish_waiting};
use crate::ports::{Rules, Screened, WalletFacts};
use crate::price::limit_request;
use crate::queries::{
    Approved, Bound, FindMore, HashOf, ItemsOf, LockMovement, NoteHold, Step, Use,
};
use crate::reason::reason;
use crate::stored::{Stored, load};
use crate::{Engine, MovementError, MovementState};

pub(crate) async fn step(
    tx: &mut Tx<'_>,
    id: MovementId,
    (from, to): (MovementState, MovementState),
    reason: Option<&str>,
    now: i64,
) -> Result<(), Fault> {
    let done = tx
        .optional::<Step>((row(id.to_bytes()), from.code(), to.code(), reason, now))
        .await?;
    match done {
        Some((true,)) => Ok(()),
        _ => Err(MovementError::IllegalTransition.into()),
    }
}

/// Locks the movement and tells from which state it goes on: `received`, or waiting with the
/// approval of the second person. Nothing for any other.
async fn begins(tx: &mut Tx<'_>, id: MovementId) -> Result<Option<MovementState>, Fault> {
    use MovementState::{AwaitingApproval, Received};
    let ids = [row(id.to_bytes())];
    let states = tx.lock::<LockMovement>(&ids).await?;
    let state = states.into_iter().find_map(|(state,)| state);
    Ok(match state.as_deref().and_then(MovementState::of) {
        Some(Received) => Some(Received),
        Some(AwaitingApproval) => {
            let approved = tx.optional::<Approved>((row(id.to_bytes()),)).await?;
            approved.map(|_| AwaitingApproval)
        }
        _ => None,
    })
}

impl Engine {
    /// Has the directory ask about the owners of both ends, before any transaction of a step.
    pub(crate) async fn learn_owners(
        &self,
        ctx: &mut Context,
        id: MovementId,
        purpose: &str,
    ) -> Result<(), Fault> {
        let movement = self.movement(ctx, id).await?;
        let ends = [&movement.source, &movement.destination];
        let named: Vec<_> = ends
            .iter()
            .filter_map(|e| wallet_of(e, "source").ok())
            .collect();
        self.parts.directory.learn(ctx, purpose, &named).await?;
        match movement.quote_id.filter(|_| movement.counter.is_some()) {
            Some(quote) => self.learn_counter(ctx, quote, purpose).await,
            None => Ok(()),
        }
    }

    /// Carries out a movement that is still `received`; does nothing for any other.
    pub(crate) async fn carry_out(
        &self,
        ctx: &mut Context,
        id: MovementId,
        cause: Cause,
        approved: Option<&Approval>,
    ) -> Result<(), Fault> {
        // Read before anything is checked, so that what ended before now counts.
        let heard = self.learn_ends(ctx).await?;
        self.learn_owners(ctx, id, "movement.Submit").await?;
        let ids = [row(id.to_bytes())];
        let ids = &ids;
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let Some(found) = rx.optional::<FindMore>((ids,)).await? else {
                        return Ok::<_, Fault>(None);
                    };
                    let mandate = rx.optional::<Bound>((found.3,)).await?;
                    let item = rx.optional::<ItemsOf>((ids,)).await?;
                    Ok(Some((found, mandate, item)))
                })
            })
            .await?;
        let Some((found, mandate, item)) = found else {
            return Err(Fault::Damaged("movement"));
        };
        let open = [MovementState::Received, MovementState::AwaitingApproval];
        if !open.iter().any(|state| state.code() == found.10) {
            return Box::pin(self.onward(ctx, id)).await;
        }
        if !heard {
            return Err(Fault::EndsUnknown);
        }
        let (class, hash) = match (mandate, item) {
            (Some(mandate), _) => (ProofClass::Mandate, *mandate.2.as_bytes()),
            (None, Some(item)) => (ProofClass::Company, *item.2.as_bytes()),
            (None, None) => (ProofClass::Person, *found.5.as_bytes()),
        };
        let authority = Authority {
            cause,
            class,
            hash,
            approved,
        };
        let refused = match self.advance(ctx, id, &authority).await {
            // What may leave goes on at once; without a permission it stays as it is.
            Ok(None) => return Box::pin(self.onward(ctx, id)).await,
            Ok(Some(refused)) => refused,
            Err(fault) => match reason(&fault) {
                Some(refused) => refused,
                None => return Err(fault),
            },
        };
        self.point()?;
        let refused = refused.as_str();
        let boundary = Boundary::new("movement.CarryOut", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Self::proven(cause, class, hash), |tx| {
            Box::pin(self.refuse(tx, id, refused))
        })
        .await
    }

    async fn refuse(&self, tx: &mut Tx<'_>, id: MovementId, reason: &str) -> Result<(), Fault> {
        use MovementState::{Checking, Refused};
        let Some(from) = begins(tx, id).await? else {
            return Ok(());
        };
        let now = self.now();
        step(tx, id, (from, Checking), None, now).await?;
        self.point()?;
        step(tx, id, (Checking, Refused), Some(reason), now).await?;
        self.point()?;
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish(tx, &stored).await?;
        self.point()
    }

    /// Feature and channel, then the state of parties and endpoints.
    async fn standing(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
    ) -> Result<(&'static Definition, Rules, WalletFacts, Receiver), Fault> {
        let kind = stored.movement.movement_type.as_str();
        let definition = definition_at(kind, stored.movement.definition_version)
            .ok_or(MovementError::TypeNotAvailable)?;
        let rules = self
            .parts
            .configuration
            .rules(kind, stored.movement.amount.currency())
            .ok_or(MovementError::TypeNotAvailable)?;
        let (_, from, mut to) = match &stored.service {
            Some(served) => self.served_ends(tx, stored, served).await?,
            None => {
                self.ends(
                    tx,
                    kind,
                    stored.party,
                    (stored.source, stored.destination),
                    stored.counter.as_ref(),
                )
                .await?
            }
        };
        // Without the settings of the sending the movement gets no hold (`send_until`).
        let sending = outbound(kind).then(|| self.send_rules(stored)).flatten();
        if sending.is_some_and(|rules| rules.cut_off(stored.movement.amount.minor_units())) {
            return Err(CutOff.into());
        }
        self.still_shop(tx, stored, &mut to).await?;
        if to.owner != stored.destination_party {
            return Err(MovementError::DestinationNotUsable.into());
        }
        self.still_allowed(tx, &rules, stored).await?;
        Ok((definition, rules, from, to))
    }

    /// Keeps a movement that needs a second person waiting (MOV-052): standing and approval
    /// are checked, nothing is reserved, and all checks run again after the decision. Answers
    /// the movement that goes on to its booking; nothing if it waits or is not open.
    pub(crate) async fn route(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
    ) -> Result<Option<(Stored, Vec<KeptApproval>)>, Fault> {
        use MovementState::{AwaitingApproval, Checking, Received};
        let Some(begun) = begins(tx, id).await? else {
            return Ok(None);
        };
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let Some((rule, until)) = self.second_needed(tx, begun, &stored).await? else {
            // What all holders have confirmed ends with its content.
            let ended = begun == AwaitingApproval
                && matches!(self.need(tx, &stored).await?,
                    Some((_, until, named)) if !named.is_empty() && self.now() >= until);
            if ended {
                self.ended(tx, id, MovementState::Expired, None).await?;
                return Ok(None);
            }
            let kept = self.confirmations(tx, &stored).await?;
            return Ok(Some((stored, kept)));
        };
        self.point()?;
        step(tx, id, (Received, Checking), None, self.now()).await?;
        self.point()?;
        let (.., to) = self.standing(tx, &stored).await?;
        self.live(tx, id).await?;
        self.approved(tx, &stored, &to).await?;
        self.point()?;
        step(tx, id, (Checking, AwaitingApproval), None, self.now()).await?;
        self.point()?;
        let waiting = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish_waiting(tx, &waiting, &rule, until).await?;
        self.point()?;
        Ok(None)
    }

    /// The rule and end of the second person that a movement still has to wait for.
    async fn second_needed(
        &self,
        tx: &mut Tx<'_>,
        begun: MovementState,
        stored: &Stored,
    ) -> Result<Option<(String, i64)>, Fault> {
        if begun != MovementState::Received {
            return Ok(None);
        }
        let need = self.need(tx, stored).await?;
        Ok(need.map(|(rule, until, _)| (rule, until)))
    }

    /// The first part of the booking: every check, the counters of the limits and the state
    /// `authorised`. False if the movement is not open any more.
    pub(crate) async fn authorise(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<bool, Fault> {
        use MovementState::{Authorised, Checking};
        let Some(begun) = begins(tx, id).await? else {
            return Ok(false);
        };
        self.point()?;
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        // A movement that still waits for a second person is never booked.
        if self.second_needed(tx, begun, &stored).await?.is_some() {
            return Err(Fault::Damaged("approval"));
        }
        let now = self.now();
        step(tx, id, (begun, Checking), None, now).await?;
        self.point()?;
        let (_, rules, from, to) = self.standing(tx, &stored).await?;
        self.live(tx, id).await?;
        self.holders_agree(tx, &stored, &from).await?;
        self.abroad_as_quoted(tx, &stored).await?;
        self.still_exchanged(tx, &stored).await?;
        let plus = self.approved(tx, &stored, &to).await?;
        self.point()?;
        self.limits(tx, &rules, &stored, (&from, &to), plus).await?;
        self.point()?;
        self.screened(tx, &stored).await?;
        self.point()?;
        let counted = tx.optional::<Use>((row(id.to_bytes()), now)).await?;
        if !matches!(counted, Some((true,))) {
            return Err(MovementError::MandateNotValid.into());
        }
        Self::unpaid(tx, &stored).await?;
        if stored.movement.movement_type.as_str() == CLAIM {
            // It waits for its claimant with the reservation that the same commit books.
            self.opened(tx, id, now).await?;
            step(
                tx,
                id,
                (Checking, MovementState::AwaitingApproval),
                None,
                now,
            )
            .await?;
            self.point()?;
            return Ok(true);
        }
        step(tx, id, (Checking, Authorised), None, now).await?;
        self.point()?;
        // What can still fail stays reserved until its end (`settle`, `withdrawn`).
        if !held_first(&stored) {
            self.parts.pricing.confirm_limits(tx, id).await?;
            self.point()?;
        }
        Ok(true)
    }

    /// The last part of the booking: the movement is completed, with its event.
    pub(crate) async fn complete(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<(), Fault> {
        use MovementState::{Authorised, Completed};
        self.point()?;
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        if stored.movement.state == MovementState::AwaitingApproval {
            return self.announce_claim(tx, &stored).await;
        }
        step(tx, id, (Authorised, Completed), None, self.now()).await?;
        self.point()?;
        let done = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish(tx, &done).await?;
        self.point()
    }

    /// Compares the content written again with what was approved (MOV-051). Tells whether the
    /// stronger approval was asked.
    async fn approved(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &Receiver,
    ) -> Result<bool, Fault> {
        let (content, plus) = self.written(tx, stored, to).await?;
        let hash = tx.optional::<HashOf>((&content,)).await?;
        if hash.is_none_or(|(hash,)| hash.as_bytes() != &stored.approval_hash) {
            return Err(MovementError::ApprovalInvalid.into());
        }
        Ok(plus)
    }

    async fn limits(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        stored: &Stored,
        (from, to): (&WalletFacts, &Receiver),
        plus: bool,
    ) -> Result<(), Fault> {
        let movement = &stored.movement;
        let at =
            Instant::from_unix_millis(stored.created_ms).map_err(|_| Fault::Damaged("instant"))?;
        let request = limit_request(
            &movement.movement_type,
            at,
            (movement.amount, movement.received),
            from,
            to,
            (plus, stored.counter.is_some()),
        )?;
        let pricing = &self.parts.pricing;
        let locked = pricing
            .lock_limits(tx, &rules.limits, &rules.rates, request)
            .await?;
        // Read only now: from here no other movement can change what counts.
        let balance = if locked.needs_balance() && to.limits.is_some() {
            let destination = crate::stored::wallet(stored.destination)?;
            let wallet = self.parts.wallets.balance(tx, destination).await?;
            Some(wallet.booked)
        } else {
            None
        };
        let reserved = pricing
            .reserve_limits(tx, &rules.rates, locked, movement.movement_id, balance)
            .await?;
        match reserved {
            Reserved::Yes => Ok(()),
            Reserved::No(verdict) => Err(match verdict.refusal {
                Some(refusal) => {
                    PricingFault::from(PricingRefusal::Limit(Box::new(refusal))).into()
                }
                None => MovementError::ApprovalInvalid.into(),
            }),
        }
    }

    async fn screened(&self, tx: &mut Tx<'_>, stored: &Stored) -> Result<(), Fault> {
        let answer = self.screening(tx, stored).await?;
        match answer {
            Screened::Clear => Ok(()),
            Screened::Refused | Screened::Missing => {
                Err(MovementError::RefusedForSafety { reference: None }.into())
            }
        }
    }

    pub(crate) async fn screening(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
    ) -> Result<Screened, Fault> {
        let screening = &self.parts.screening;
        let amount = stored.movement.amount;
        let answer = if outbound(stored.movement.movement_type.as_str()) {
            let account = kit_ids::OutsideAccountId::from_bytes(*stored.destination.as_bytes());
            let account = account.map_err(|_| Fault::Damaged("account"))?;
            screening
                .screen_payee(tx, stored.party, account, amount)
                .await?
        } else {
            let parties = (stored.party, stored.destination_party);
            let id = stored.movement.movement_id;
            if stored.program {
                screening.screen_program(tx, id, parties, amount).await?
            } else {
                screening.screen_movement(tx, id, parties, amount).await?
            }
        };
        Ok(answer)
    }

    /// The first part of a capture or a release: the movement takes its final state from the
    /// stored verdict, which the database checks. False if it is not on its way any more.
    pub(crate) async fn settle(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        failed: Option<&str>,
    ) -> Result<bool, Fault> {
        use MovementState::{Completed, Dispatched, Failed, Pending};
        let ids = [row(id.to_bytes())];
        let states = tx.lock::<LockMovement>(&ids).await?;
        let state = states.into_iter().find_map(|(state,)| state);
        let state = state.as_deref().and_then(MovementState::of);
        let Some(from @ (Dispatched | Pending)) = state else {
            return Ok(false);
        };
        self.point()?;
        let to = if failed.is_some() { Failed } else { Completed };
        step(tx, id, (from, to), failed, self.now()).await?;
        self.point()?;
        // The counters follow the end once, in its transaction.
        if failed.is_some() {
            self.parts.pricing.release_limits(tx, id).await?;
        } else {
            self.parts.pricing.confirm_limits(tx, id).await?;
        }
        self.point()?;
        Ok(true)
    }

    /// The end of a movement that was authorised and never sent: `failed` with this reason and
    /// the counters free, before the release of the hold. False if it was sent or ended.
    pub(crate) async fn unsent(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        reason: &str,
    ) -> Result<bool, Fault> {
        use MovementState::{Authorised, Failed};
        let states = tx.lock::<LockMovement>(&[row(id.to_bytes())]).await?;
        let state = states.into_iter().find_map(|(state,)| state);
        if state.as_deref() != Some(Authorised.code()) {
            return Ok(false);
        }
        self.point()?;
        step(tx, id, (Authorised, Failed), Some(reason), self.now()).await?;
        self.point()?;
        self.parts.pricing.release_limits(tx, id).await?;
        self.point()?;
        Ok(true)
    }

    /// The event of the movement as it now stands.
    pub(crate) async fn announce(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<(), Fault> {
        let done = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish(tx, &done).await?;
        self.point()
    }

    /// Keeps the hold of a movement that may leave, in the transaction that places it.
    pub(crate) async fn reserved(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        hold: kit_ids::HoldId,
    ) -> Result<(), Fault> {
        self.point()?;
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let deadline = self.deadline(&stored)?;
        let until = self.send_until(&stored)?;
        let noted = tx
            .optional::<NoteHold>((row(id.to_bytes()), row(hold.to_bytes()), deadline, until))
            .await?;
        match noted {
            Some((true,)) => self.point(),
            _ => Err(MovementError::IllegalTransition.into()),
        }
    }
}
