// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Carrying out a stored movement between wallets: checks in the order of MOV-013 and the
//! limits before the booking, state and event after it, all in one transaction (MOV-015). The
//! money needs no hold: the ledger takes it from what is available when it posts. A refusal
//! rolls all of it back and is then recorded on its own, so that a refused movement leaves
//! nothing behind.

use kit_contract::{Approved as Approval, KeptApproval};
use kit_db::{Cause, Context, ProofClass, Tx};
use kit_ids::{Instant, MovementId};
use pricing_limits::{PricingError, PricingRefusal, Reserved};

use crate::booking::Authority;
use crate::content::{Payment, canonical};
use crate::definitions::{Definition, definition};
use crate::engine::{Fault, Receiver, outbound, row};
use crate::events_out::{publish, publish_waiting};
use crate::ports::{Rules, Screened, WalletFacts};
use crate::price::limit_request;
use crate::queries::{
    Approved, Bound, FindMore, FindQuote, HashOf, LockMovement, NoteHold, Open, Step, Use,
};
use crate::quote::act;
use crate::stored::{Stored, load};
use crate::{Engine, MovementError, MovementState};

pub(crate) fn registered(error: &impl kit_contract::registry::ModuleError) -> String {
    kit_contract::registry::code(error).to_string()
}

/// The code of a refusal; nothing for a failure, after which the movement stays `received`.
pub(crate) fn reason(fault: &Fault) -> Option<String> {
    use wallets::Fault as Wallet;
    match fault {
        Fault::Refused(error) => Some(registered(error)),
        Fault::Ended(code) => Some(code.to_string()),
        Fault::Wallet(Wallet::Refused(error)) => Some(registered(error)),
        Fault::Wallet(Wallet::Ledger(ledger::Fault::Refused(error))) => Some(registered(error)),
        Fault::Wallet(Wallet::General(kit_errors::GeneralError::NotFound)) => {
            Some(registered(&MovementError::DestinationNotUsable))
        }
        Fault::Pricing(PricingError::Refused(error)) => Some(registered(error)),
        _ => None,
    }
}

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
        let ids = [row(id.to_bytes())];
        let ids = &ids;
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let Some(found) = rx.optional::<FindMore>((ids,)).await? else {
                        return Ok::<_, Fault>(None);
                    };
                    let mandate = rx.optional::<Bound>((found.3,)).await?;
                    Ok(Some((found, mandate)))
                })
            })
            .await?;
        let Some((found, mandate)) = found else {
            return Err(Fault::Damaged("movement"));
        };
        let open = [MovementState::Received, MovementState::AwaitingApproval];
        if !open.iter().any(|state| state.code() == found.10) {
            return Box::pin(self.onward(ctx, id)).await;
        }
        if !heard {
            return Err(Fault::EndsUnknown);
        }
        let (class, hash) = match mandate {
            Some(mandate) => (ProofClass::Mandate, *mandate.2.as_bytes()),
            None => (ProofClass::Person, *found.5.as_bytes()),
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
        let definition = definition(kind)
            .filter(|known| known.version == stored.movement.definition_version)
            .ok_or(MovementError::TypeNotAvailable)?;
        let rules = self
            .parts
            .configuration
            .rules(kind, stored.movement.amount.currency())
            .ok_or(MovementError::TypeNotAvailable)?;
        let (_, from, to) = self
            .ends(tx, kind, stored.party, stored.source, stored.destination)
            .await?;
        if to.owner != stored.destination_party {
            return Err(MovementError::DestinationNotUsable.into());
        }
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
        step(tx, id, (Checking, Authorised), None, now).await?;
        self.point()?;
        // What can still fail stays reserved until its end (`settle`, `withdrawn`).
        if !outbound(stored.movement.movement_type.as_str()) {
            self.parts.pricing.confirm_limits(tx, id).await?;
            self.point()?;
        }
        Ok(true)
    }

    /// The last part of the booking: the movement is completed, with its event.
    pub(crate) async fn complete(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<(), Fault> {
        use MovementState::{Authorised, Completed};
        self.point()?;
        step(tx, id, (Authorised, Completed), None, self.now()).await?;
        self.point()?;
        let done = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish(tx, &done).await?;
        self.point()
    }

    /// The canonical content of a stored movement, written again from what would be posted,
    /// and whether the stronger approval was asked.
    pub(crate) async fn written(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &Receiver,
    ) -> Result<(String, bool), Fault> {
        let movement = &stored.movement;
        let quote = movement.quote_id.ok_or(Fault::Damaged("quote"))?;
        let found = tx.optional::<FindQuote>((row(quote.to_bytes()),)).await?;
        let found = found.ok_or(Fault::Damaged("quote"))?;
        let until = Instant::from_unix_millis(found.12).map_err(|_| Fault::Damaged("instant"))?;
        let content = canonical(&Payment {
            act: act(movement.movement_type.as_str()),
            quote: &quote.to_string(),
            until: &until.to_string(),
            amount: movement.amount,
            to_account: &to.account,
            to_name: &to.name,
            charges: stored.fee.checked_add(stored.tax)?,
            total: movement.total.ok_or(Fault::Damaged("total"))?,
        });
        Ok((content, found.13 == "approve_plus"))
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
            plus,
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
                    PricingError::from(PricingRefusal::Limit(Box::new(refusal))).into()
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
            let other = stored.destination_party;
            screening.screen(tx, stored.party, other, amount).await?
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
        let noted = tx
            .optional::<NoteHold>((row(id.to_bytes()), row(hold.to_bytes()), deadline))
            .await?;
        match noted {
            Some((true,)) => self.point(),
            _ => Err(MovementError::IllegalTransition.into()),
        }
    }

    /// Carries out every movement that was stored at or before `before_ms` and is still
    /// `received`, as after a crash (MOV-061), `page` at a time, the oldest first. A movement
    /// that fails does not stop those behind it. Answers how many were carried out.
    ///
    /// # Errors
    /// The first failure, after all were tried; a failed movement stays for the next run.
    pub async fn resume(
        &self,
        ctx: &mut Context,
        before_ms: i64,
        page: u16,
    ) -> Result<usize, Fault> {
        let mut first = self.expire(ctx, page).await.err();
        first = first.or(self.tell_guard(ctx, page).await.err());
        let (mut after, mut last, mut done) = (i64::MIN, row([0; 16]), 0_usize);
        loop {
            let asked = (before_ms, i64::from(page.max(1)), after, last);
            let open = ctx.read_boxed(|rx| Box::pin(rx.all::<Open>(asked))).await?;
            let Some(&(id, created)) = open.last() else {
                break;
            };
            (after, last) = (created, id);
            for (id, _) in open {
                let id =
                    MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"));
                let carried = match id {
                    Ok(id) => {
                        let job = Cause::job("movement.Resume");
                        self.carry_out(ctx, id, job, None).await
                    }
                    Err(fault) => Err(fault),
                };
                match carried {
                    Ok(()) => done = done.saturating_add(1),
                    Err(fault) => first = first.or(Some(fault)),
                }
            }
        }
        first = first.or(Box::pin(self.send_due(ctx, page)).await.err());
        first = first.or(self.tell_exceptions(ctx, page).await.err());
        first.map_or(Ok(done), Err)
    }
}
