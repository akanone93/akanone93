// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `pin.SetPin`: a first PIN, a change with the present one, or a new one with a full set of
//! proofs.

use proofs::{Hash, Instant};

use super::attempt;
use super::check::refuse;
use super::plan::{Next, Plan, Typing};
use super::proof::Subject;
use crate::content::Confirmed;
use crate::request::{CallKey, PinSet, SetPin};
use crate::rules::count::State;
use crate::service::PinService;
use crate::store::answer::{self, Call, Refused, Set, Slot, Step};
use crate::store::person::{self, Signal, Stored, Verifier};
use crate::store::phone::{self, KnownPhone};
use crate::store::recovery::{self, End, Recovery};
use crate::store::{Tx, lock_person, report};
use crate::{Guard, KeyService, Missing, PinError, Source};

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Sets a PIN after both entries were compared. A present PIN is replaced only with itself
    /// or with a full set of proofs over the same content, which is checked here. The guard is
    /// told at once and again until it has confirmed.
    ///
    /// # Errors
    /// [`PinError::EntriesDiffer`], [`PinError::TooWeak`], [`PinError::UsedBefore`] and the
    /// errors of an envelope or a proof; then the present PIN stays valid.
    pub async fn set_pin(&self, key: &CallKey, call: &SetPin) -> Result<PinSet, PinError> {
        let now = self.source.now()?;
        let slot = Slot {
            call: Call::SetPin,
            key: key.as_str(),
        };
        let request = call.hash();
        let step = match self.earlier(slot, request).await? {
            Some(step @ (Step::Refused(_) | Step::Right(..) | Step::Done(..))) => step,
            _ => self.set_new(slot, request, call, now).await?,
        };
        let (set, proof) = match step {
            Step::Refused(refused) => return Err(refused.error(now)),
            Step::Done(set, proof) => (set, proof),
            _ => {
                let content = &call.second.content;
                let confirmed = Confirmed::read(content).ok_or(PinError::EnvelopeInvalid)?;
                let subject = Subject {
                    party: &call.party,
                    purpose: confirmed.purpose(),
                    signed_hash: self.signed(content, &call.second.shown).hash(),
                };
                self.proof_of(slot, &subject, now).await?
            }
        };
        Ok(PinSet {
            set_at: set.at,
            way: set.way,
            proof,
        })
    }

    async fn set_new(
        &self,
        slot: Slot<'_>,
        request: Hash,
        call: &SetPin,
        now: Instant,
    ) -> Result<Step, PinError> {
        let next = match self.open_entries(call, now).await {
            Ok(typing) => {
                let next = self.plan(slot, request, call, &typing, now).await;
                if let Some(present) = &typing.present
                    && matches!(
                        next,
                        Err(PinError::NotSet)
                            | Ok(Next::Stands(Step::Refused(
                                Refused::Wait(_) | Refused::Locked
                            )))
                    )
                {
                    self.work_anyway(&call.party, &present.pin).await;
                }
                next.map(|next| (typing, next))
            }
            Err(error) => Err(error),
        };
        match next {
            Ok((_, Next::Stands(step))) => Ok(step),
            Ok((typing, Next::GoOn(plan))) => self.go_on(slot, call, &typing, &plan).await,
            Err(error) => {
                let signal = match error {
                    PinError::EnvelopeInvalid => Signal::EnvelopeRefused,
                    PinError::ProofInvalid => Signal::RecoveryProofRefused,
                    _ => return Err(error),
                };
                self.trace(signal, &call.party, now).await?;
                Err(error)
            }
        }
    }

    /// Compares the present PIN, where there is one. The attempt is taken back only if nobody
    /// has learned from it that the PIN was wrong.
    async fn go_on(
        &self,
        slot: Slot<'_>,
        call: &SetPin,
        typing: &Typing,
        plan: &Plan,
    ) -> Result<Step, PinError> {
        let step = match (&typing.present, &plan.old) {
            (Some(present), Some(old)) => {
                match self.is_stored(&call.party, &present.pin, &old.stored).await {
                    Ok(true) => self.renew(slot, call, typing, plan).await,
                    Ok(false) => return self.close(slot, call, plan, Close::Wrong).await,
                    Err(error) => Err(error),
                }
            }
            _ => self.renew(slot, call, typing, plan).await,
        };
        if step.is_err()
            && let Some(attempt) = plan.attempt()
        {
            let attempt = (attempt, &plan.settings);
            self.give_back(slot, &call.party, attempt).await?;
        }
        step
    }

    /// Compares the new PIN with the last ones and stores it. The present one was right, so
    /// nobody learns something about the last ones without a counted attempt.
    async fn renew(
        &self,
        slot: Slot<'_>,
        call: &SetPin,
        typing: &Typing,
        plan: &Plan,
    ) -> Result<Step, PinError> {
        let party = &call.party;
        let new = &typing.first.pin;
        let mut is_old = false;
        for stored in &plan.history {
            is_old |= self.is_stored(party, new, stored).await?;
        }
        if is_old {
            return self.close(slot, call, plan, Close::UsedBefore).await;
        }
        let stored = self.store_form(party, new).await?;
        let new = Close::New(typing, &stored);
        let step = self.close(slot, call, plan, new).await?;
        if matches!(step, Step::Right(..) | Step::Done(..)) {
            self.tell_guard_now().await;
        }
        Ok(step)
    }

    /// The deciding transaction. What has changed since the plan is looked at again.
    async fn close(
        &self,
        slot: Slot<'_>,
        call: &SetPin,
        plan: &Plan,
        close: Close<'_>,
    ) -> Result<Step, PinError> {
        let now = self.source.now()?;
        let party = &call.party;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, party).await?;
        let present = answer::find(&tx, slot).await?.map(|answer| answer.step);
        if present.as_ref() != Some(&plan.step) {
            // The same call has been decided at the same moment.
            return present.ok_or(PinError::EnvelopeInvalid);
        }
        let old = person::verifier(&tx, party).await?;
        let step = match (&old, close) {
            _ if !is_unchanged(plan, old.as_ref()) => {
                refuse(&tx, slot, Refused::EnvelopeInvalid).await?
            }
            (Some(old), Close::Wrong) => {
                Step::Refused(attempt::wrong(&tx, slot, party, old, &plan.settings, now).await?)
            }
            (Some(old), _) if plan.attempt().is_some() && old.count.state == State::Locked => {
                refuse(&tx, slot, Refused::Locked).await?
            }
            (_, Close::New(typing, stored)) => {
                self.write(&tx, slot, call, plan, (typing, stored), now)
                    .await?
            }
            (_, Close::Wrong | Close::UsedBefore) => {
                let step = Step::Refused(Refused::UsedBefore);
                let matched = plan.attempt().map(|_| true);
                answer::go_on(&tx, slot, &step, matched).await?;
                if let (Some(old), Some(attempt)) = (&old, plan.attempt()) {
                    attempt::begin_again(&tx, party, old, attempt).await?;
                }
                step
            }
        };
        tx.commit().await?;
        Ok(step)
    }

    /// Writes the new PIN with everything that belongs to it.
    async fn write(
        &self,
        tx: &Tx<'_>,
        slot: Slot<'_>,
        call: &SetPin,
        plan: &Plan,
        (typing, stored): (&Typing, &Stored),
        now: Instant,
    ) -> Result<Step, PinError> {
        let party = &call.party;
        if plan.old.as_ref().is_some_and(|old| now <= old.set_at) {
            return Err(PinError::NotAvailable(Missing::Machine));
        }
        if let Some(enough) = &plan.way.enough {
            if phone::is_used(tx, &enough.used).await? {
                return Err(PinError::ProofInvalid);
            }
            phone::use_up(tx, party, &enough.used, now).await?;
        }
        if let Some(id) = &call.approval {
            if !matches!(recovery::find(tx, id).await?, Recovery::Open(_)) {
                return Err(PinError::ProofInvalid);
            }
            recovery::end(tx, id, Some(party), End::Completed, now).await?;
        }
        let set = Set {
            at: now,
            way: plan.way.way,
        };
        let step = match typing.second.confirmed.phone {
            Some(_) => Step::Right(set, self.name_proof(now)?),
            None => Step::Done(set, None),
        };
        answer::go_on(tx, slot, &step, plan.attempt().map(|_| true)).await?;
        person::replace(tx, party, stored, (now, set.way), plan.settings.history()).await?;
        report::insert(tx, party, &set, now).await?;
        person::signal(tx, Signal::PinChanged, party, now).await?;
        if let Some(keys) = typing.second.confirmed.phone {
            let phone = KnownPhone {
                phone_key: keys.phone_key,
                approval_key: keys.approval_key,
                device: typing.second.origin.device.clone(),
                since: now,
                first: plan.way.enough.is_none(),
            };
            phone::note(tx, party, &phone).await?;
        }
        Ok(step)
    }
}

/// What the slow part has found.
enum Close<'a> {
    /// The present PIN is wrong.
    Wrong,
    /// The new PIN is one of the last ones.
    UsedBefore,
    New(&'a Typing, &'a Stored),
}

/// Whether the person still has the PIN that the plan was made for. A new PIN or an end of the
/// PIN in between makes the plan void.
fn is_unchanged(plan: &Plan, now: Option<&Verifier>) -> bool {
    match (&plan.old, now) {
        (None, None) => true,
        (Some(before), Some(now)) => {
            before.stored.salt == now.stored.salt
                && (before.count.state == State::Ended) == (now.count.state == State::Ended)
        }
        _ => false,
    }
}
