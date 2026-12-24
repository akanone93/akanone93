// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `pin.CheckPin`: one envelope, one attempt, at most one proof.

use proofs::{Hash, Instant, PinPurpose};

use super::attempt;
use super::entry::Typed;
use super::evidence::{Enough, Matter};
use super::proof::Subject;
use crate::request::{CallKey, CheckPin};
use crate::rules::count::State;
use crate::rules::sets::Case;
use crate::service::PinService;
use crate::settings::Settings;
use crate::store::answer::{self, Attempt, Call, Head, Refused, Set, Slot, Step};
use crate::store::person::{self, Signal, Stored, Verifier};
use crate::store::phone::{self, KnownPhone};
use crate::store::recovery::{self, End};
use crate::store::{Tx, lists, lock_person, number};
use crate::{Guard, KeyService, PinError, Source};

/// A counted attempt that waits for the comparison.
struct Counted {
    attempt: Attempt,
    verifier: Verifier,
    settings: Settings,
    /// For the content `phone_add`.
    enough: Option<Enough>,
}

/// What follows from the count.
enum Next {
    Compare(Box<Counted>),
    /// Nothing is compared: this is the stored step.
    Stands(Step),
}

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Opens one envelope and compares the PIN. A right PIN gives exactly one PIN proof; the
    /// same call gets the stored answer. The attempt is stored before the PIN is compared.
    ///
    /// # Errors
    /// [`PinError::Wrong`], [`PinError::Wait`], [`PinError::Locked`] and
    /// [`PinError::EnvelopeInvalid`] as the contract says; [`PinError::ProofInvalid`] for a new
    /// phone without a full set of proofs; [`PinError::NotAvailable`], after which the same call
    /// may be repeated.
    pub async fn check_pin(&self, key: &CallKey, call: &CheckPin) -> Result<String, PinError> {
        let now = self.source.now()?;
        let slot = Slot {
            call: Call::CheckPin,
            key: key.as_str(),
        };
        let subject = Subject {
            party: &call.party,
            purpose: call.purpose,
            signed_hash: self.signed(&call.entry.content, &call.entry.shown).hash(),
        };
        let request = call.hash();
        let step = match self.earlier(slot, request).await? {
            Some(step @ (Step::Refused(_) | Step::Right(..) | Step::Done(..))) => step,
            _ => self.compare_entry(slot, request, call, now).await?,
        };
        if let Step::Refused(refused) = step {
            return Err(refused.error(now));
        }
        let (_, proof) = self.proof_of(slot, &subject, now).await?;
        proof.ok_or(PinError::EnvelopeInvalid)
    }

    /// What is stored under this key. Refused if it belongs to another call.
    pub(super) async fn earlier(
        &self,
        slot: Slot<'_>,
        request: Hash,
    ) -> Result<Option<Step>, PinError> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        same_call(&tx, slot, request).await
    }

    async fn compare_entry(
        &self,
        slot: Slot<'_>,
        request: Hash,
        call: &CheckPin,
        now: Instant,
    ) -> Result<Step, PinError> {
        let next = match self.open_entry(&call.party, &call.entry, now).await {
            Ok(typed) => {
                let next = self.count_entry(slot, request, call, &typed, now).await;
                if is_barred(&next) {
                    self.work_anyway(&call.party, &typed.pin).await;
                }
                next.map(|next| (typed, next))
            }
            Err(error) => Err(error),
        };
        let (typed, counted) = match next {
            Ok((_, Next::Stands(step))) => return Ok(step),
            Ok((typed, Next::Compare(counted))) => (typed, counted),
            Err(error) => {
                let signal = match error {
                    PinError::EnvelopeInvalid => Signal::EnvelopeRefused,
                    PinError::ProofInvalid => Signal::EnrolmentRefused,
                    _ => return Err(error),
                };
                self.trace(signal, &call.party, now).await?;
                return Err(error);
            }
        };
        let compared = self
            .is_stored(&call.party, &typed.pin, &counted.verifier.stored)
            .await;
        match compared {
            Ok(is_right) => {
                let renewed = self.renewed(call, &typed, &counted, is_right).await;
                self.judge(slot, call, &typed, &counted, (is_right, renewed))
                    .await
            }
            Err(error) => {
                let attempt = (counted.attempt, &counted.settings);
                self.give_back(slot, &call.party, attempt).await?;
                Err(error)
            }
        }
    }

    /// Checks everything that does not need the PIN, uses the one-time number and stores the
    /// attempt.
    async fn count_entry(
        &self,
        slot: Slot<'_>,
        request: Hash,
        call: &CheckPin,
        typed: &Typed,
        now: Instant,
    ) -> Result<Next, PinError> {
        if typed.purpose() != call.purpose || call.purpose == PinPurpose::Change {
            return Err(PinError::EnvelopeInvalid);
        }
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, &call.party).await?;
        let renews = typed.confirmed.phone.is_some();
        self.admit(&tx, &call.party, typed.origin.phone_key, renews, now)
            .await?;
        let earlier = same_call(&tx, slot, request).await?;
        if let Some(step @ (Step::Refused(_) | Step::Right(..) | Step::Done(..))) = earlier {
            return Ok(Next::Stands(step));
        }
        let verifier = person::verifier(&tx, &call.party).await?;
        let verifier = verifier
            .filter(|verifier| verifier.count.state != State::Ended)
            .ok_or(PinError::NotSet)?;
        let settings = lists::settings(&tx).await?;
        let enough = self.check_phone(&tx, call, typed, &settings, now).await?;
        let step = match earlier {
            // It was counted, and then the service stopped. It is not counted again, and it is
            // compared only while its own count still stands.
            Some(Step::Counted(attempt)) if attempt.round == verifier.round => {
                Step::Counted(attempt)
            }
            Some(Step::Counted(_)) => {
                let step = Step::Refused(Refused::EnvelopeInvalid);
                answer::go_on(&tx, slot, &step, None).await?;
                step
            }
            Some(_) => {
                let step = attempt::count(&tx, &call.party, &verifier, &settings, now).await?;
                answer::go_on(&tx, slot, &step, None).await?;
                step
            }
            None => {
                let bound = typed.bound(&call.party);
                number::spend(&tx, &typed.number, &bound, now, slot.key).await?;
                let step = attempt::count(&tx, &call.party, &verifier, &settings, now).await?;
                let head = Head {
                    request,
                    party: &call.party,
                    channel: typed.origin.channel,
                    device: &typed.origin.device,
                    typed_at: typed.time,
                    now,
                };
                answer::insert(&tx, slot, &head, &step).await?;
                step
            }
        };
        tx.commit().await?;
        Ok(match step {
            Step::Counted(attempt) => Next::Compare(Box::new(Counted {
                attempt,
                verifier,
                settings,
                enough,
            })),
            step => Next::Stands(step),
        })
    }

    /// A known phone keeps its name. A new one needs a full set of proofs beside the PIN.
    async fn check_phone(
        &self,
        tx: &Tx<'_>,
        call: &CheckPin,
        typed: &Typed,
        settings: &Settings,
        now: Instant,
    ) -> Result<Option<Enough>, PinError> {
        let phones = phone::known(tx, &call.party).await?;
        let mut own = phones
            .iter()
            .filter(|phone| Some(phone.phone_key) == typed.origin.phone_key);
        if own.any(|phone| phone.device != typed.origin.device) {
            return Err(PinError::EnvelopeInvalid);
        }
        if typed.confirmed.phone.is_none() {
            let none = call.proofs.is_empty() && call.approval.is_none();
            return if none {
                Ok(None)
            } else {
                Err(PinError::ProofInvalid)
            };
        }
        let matter = Matter {
            case: Case::NewPhone,
            party: &call.party,
            content: &call.entry.content,
            phone_key: typed.origin.phone_key,
            phones: &phones,
            approval: call.approval.as_ref(),
            settings,
            now,
        };
        self.check_set(tx, &matter, &call.proofs).await.map(Some)
    }

    /// The same PIN under the newest verifier key, where it stands under an older one. If the
    /// key service does not answer now, then it is done with the next right PIN.
    async fn renewed(
        &self,
        call: &CheckPin,
        typed: &Typed,
        counted: &Counted,
        is_right: bool,
    ) -> Option<Stored> {
        let stored = &counted.verifier.stored;
        if !is_right || stored.key == self.setup.verifier_key {
            return None;
        }
        self.bound_to_newest(&call.party, &typed.pin, stored.salt)
            .await
            .ok()
    }

    async fn judge(
        &self,
        slot: Slot<'_>,
        call: &CheckPin,
        typed: &Typed,
        counted: &Counted,
        (is_right, renewed): (bool, Option<Stored>),
    ) -> Result<Step, PinError> {
        let now = self.source.now()?;
        let party = &call.party;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, party).await?;
        let present = answer::find(&tx, slot).await?.map(|answer| answer.step);
        if present != Some(Step::Counted(counted.attempt)) {
            // The same call has been judged at the same moment.
            return present.ok_or(PinError::EnvelopeInvalid);
        }
        let verifier = person::verifier(&tx, party).await?;
        let verifier = verifier.filter(|verifier| {
            verifier.stored.salt == counted.verifier.stored.salt
                && verifier.count.state != State::Ended
        });
        let step = match verifier {
            None => refuse(&tx, slot, Refused::EnvelopeInvalid).await?,
            Some(verifier) if !is_right => Step::Refused(
                attempt::wrong(&tx, slot, party, &verifier, &counted.settings, now).await?,
            ),
            Some(verifier) if verifier.count.state == State::Locked => {
                refuse(&tx, slot, Refused::Locked).await?
            }
            Some(verifier) => {
                let set = Set {
                    at: verifier.set_at,
                    way: verifier.way,
                };
                let step = Step::Right(set, self.name_proof(now)?);
                answer::go_on(&tx, slot, &step, Some(true)).await?;
                attempt::begin_again(&tx, party, &verifier, counted.attempt).await?;
                if let Some(renewed) = &renewed {
                    person::rebind(&tx, party, renewed).await?;
                }
                if let Some(enough) = &counted.enough {
                    note_phone(&tx, call, typed, enough, now).await?;
                }
                step
            }
        };
        tx.commit().await?;
        Ok(step)
    }
}

/// The step of the call under this key. Refused if the key belongs to another call.
/// Whether the PIN is not compared because the person is unknown or may not try now.
fn is_barred(next: &Result<Next, PinError>) -> bool {
    matches!(
        next,
        Err(PinError::NotSet)
            | Ok(Next::Stands(Step::Refused(
                Refused::Wait(_) | Refused::Locked
            )))
    )
}

pub(super) async fn same_call(
    tx: &Tx<'_>,
    slot: Slot<'_>,
    request: Hash,
) -> Result<Option<Step>, PinError> {
    match answer::find(tx, slot).await? {
        Some(answer) if answer.request != request => Err(PinError::KeyReused),
        answer => Ok(answer.map(|answer| answer.step)),
    }
}

/// Stores a refusal that says nothing about the PIN.
pub(super) async fn refuse(
    tx: &Tx<'_>,
    slot: Slot<'_>,
    refused: Refused,
) -> Result<Step, PinError> {
    let step = Step::Refused(refused);
    answer::go_on(tx, slot, &step, None).await?;
    Ok(step)
}

/// Uses the proofs up and notes the phone that the content names as known.
async fn note_phone(
    tx: &Tx<'_>,
    call: &CheckPin,
    typed: &Typed,
    enough: &Enough,
    now: Instant,
) -> Result<(), PinError> {
    phone::use_up(tx, &call.party, &enough.used, now).await?;
    if let Some(recovery) = &enough.waited {
        recovery::end(tx, recovery, Some(&call.party), End::Completed, now).await?;
    }
    let keys = typed.confirmed.phone.ok_or(PinError::EnvelopeInvalid)?;
    let phone = KnownPhone {
        phone_key: keys.phone_key,
        approval_key: keys.approval_key,
        device: typed.origin.device.clone(),
        since: now,
        first: false,
    };
    phone::note(tx, &call.party, &phone).await
}
