// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a new PIN needs: the present one, a full set of proofs, or nothing where the person
//! never had one and has no money yet.

use proofs::{ActCode, Hash, Instant, PinWay, Reference};

use super::attempt;
use super::check::same_call;
use super::entry::Typed;
use super::evidence::{Enough, Matter};
use crate::request::SetPin;
use crate::rules::count::State;
use crate::rules::sets::Case;
use crate::rules::weak::is_weak;
use crate::service::PinService;
use crate::settings::Settings;
use crate::store::answer::{self, Attempt, Head, Refused, Slot, Step};
use crate::store::person::{self, Stored, Verifier};
use crate::store::phone::{self, KnownPhone};
use crate::store::recovery::{self, Recovery};
use crate::store::{Tx, lists, lock_person, number};
use crate::{Guard, KeyService, PinError, Source};

/// The entries of a call, opened and bound to each other.
pub(super) struct Typing {
    pub(super) first: Typed,
    pub(super) second: Typed,
    pub(super) present: Option<Typed>,
}

/// How the new PIN is allowed.
pub(super) struct Way {
    pub(super) way: PinWay,
    /// The set of proofs, where one was needed.
    pub(super) enough: Option<Enough>,
}

/// A call that may go on to the slow part.
pub(super) struct Plan {
    /// The stored step.
    pub(super) step: Step,
    pub(super) way: Way,
    pub(super) old: Option<Verifier>,
    pub(super) history: Vec<Stored>,
    pub(super) settings: Settings,
}

impl Plan {
    /// The attempt with the present PIN.
    pub(super) const fn attempt(&self) -> Option<Attempt> {
        match self.step {
            Step::Counted(attempt) => Some(attempt),
            _ => None,
        }
    }
}

/// What follows.
pub(super) enum Next {
    GoOn(Box<Plan>),
    /// This is the stored step.
    Stands(Step),
}

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Opens all entries. Every later content must name the first envelope, and all come from
    /// the same phone or session.
    pub(super) async fn open_entries(
        &self,
        call: &SetPin,
        now: Instant,
    ) -> Result<Typing, PinError> {
        let first = self.open_entry(&call.party, &call.first, now).await?;
        let second = self.open_entry(&call.party, &call.second, now).await?;
        let present = match &call.present {
            Some(present) => Some(self.open_entry(&call.party, present, now).await?),
            None => None,
        };
        let envelope = Hash::of(&call.first.envelope);
        let belongs = |later: &Typed| {
            later.confirmed.first == Some(envelope)
                && later.origin == first.origin
                && later.confirmed.reference == first.confirmed.reference
        };
        let fits = first.confirmed.act == ActCode::PinNew
            && match second.confirmed.act {
                ActCode::PinAgain => true,
                ActCode::PhoneAdd => present.is_none(),
                _ => false,
            }
            && belongs(&second)
            && present.as_ref().is_none_or(|present| {
                present.confirmed.act == ActCode::PinPresent && belongs(present)
            });
        if fits {
            Ok(Typing {
                first,
                second,
                present,
            })
        } else {
            Err(PinError::EnvelopeInvalid)
        }
    }

    /// Checks everything that needs no slow computation, uses the one-time numbers, and stores
    /// the attempt with the present PIN. Entries that differ or are weak end the call here,
    /// before an attempt is counted.
    pub(super) async fn plan(
        &self,
        slot: Slot<'_>,
        request: Hash,
        call: &SetPin,
        typing: &Typing,
        now: Instant,
    ) -> Result<Next, PinError> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, &call.party).await?;
        let phone_key = typing.first.origin.phone_key;
        self.admit(&tx, &call.party, phone_key, true, now).await?;
        let earlier = same_call(&tx, slot, request).await?;
        if let Some(step @ (Step::Refused(_) | Step::Right(..) | Step::Done(..))) = earlier {
            return Ok(Next::Stands(step));
        }
        let settings = lists::settings(&tx).await?;
        let old = person::verifier(&tx, &call.party).await?;
        let way = self
            .way(&tx, call, typing, old.as_ref(), (&settings, now))
            .await?;
        if earlier.is_none() {
            spend_all(&tx, call, typing, slot.key, now).await?;
        }
        let step = match (&earlier, &old) {
            _ if !typing.first.pin.is(&typing.second.pin) => Step::Refused(Refused::EntriesDiffer),
            _ if is_weak(&typing.first.pin, &call.personal, &settings) => {
                Step::Refused(Refused::TooWeak)
            }
            (Some(Step::Counted(attempt)), Some(old)) if attempt.round == old.round => {
                Step::Counted(*attempt)
            }
            (Some(Step::Counted(_)), _) => Step::Refused(Refused::EnvelopeInvalid),
            (_, Some(old)) if typing.present.is_some() => {
                attempt::count(&tx, &call.party, old, &settings, now).await?
            }
            _ => Step::Begun,
        };
        keep(&tx, slot, (request, call, typing), (&earlier, &step), now).await?;
        let history = person::history(&tx, &call.party, settings.history()).await?;
        tx.commit().await?;
        Ok(match step {
            Step::Refused(_) => Next::Stands(step),
            _ => Next::GoOn(Box::new(Plan {
                step,
                way,
                old,
                history,
                settings,
            })),
        })
    }

    async fn way(
        &self,
        tx: &Tx<'_>,
        call: &SetPin,
        typing: &Typing,
        old: Option<&Verifier>,
        (settings, now): (&Settings, Instant),
    ) -> Result<Way, PinError> {
        let phones = phone::known(tx, &call.party).await?;
        let origin = &typing.first.origin;
        let own = phones
            .iter()
            .find(|phone| Some(phone.phone_key) == origin.phone_key);
        if own.is_some_and(|phone| phone.device != origin.device) {
            return Err(PinError::EnvelopeInvalid);
        }
        let nothing_given = call.proofs.is_empty() && call.approval.is_none();
        let without_set = |way| {
            if nothing_given {
                Ok(Way { way, enough: None })
            } else {
                Err(PinError::ProofInvalid)
            }
        };
        if typing.present.is_some() {
            return match old.map(|old| old.count.state) {
                None | Some(State::Ended) => Err(PinError::NotSet),
                Some(State::Active | State::Locked) => without_set(PinWay::Changed),
            };
        }
        let expected = phone::expected(tx, &call.party).await?;
        if old.is_none() && expected.is_none() {
            return without_set(PinWay::First);
        }
        let case = match (old, origin.phone_key) {
            (None, _) => Case::FirstAccess,
            (Some(_), None) => Case::ForgottenOnUssd,
            (Some(_), Some(_)) if own.is_some() && typing.second.confirmed.phone.is_none() => {
                Case::ForgottenOnPhone
            }
            (Some(_), Some(_)) => Case::LostPhone,
        };
        if case != Case::FirstAccess {
            is_open(tx, call, typing, now).await?;
        }
        let enough = self
            .check_set(
                tx,
                &matter(call, typing, &phones, case, settings, now),
                &call.proofs,
            )
            .await?;
        let guardian = expected.and_then(|expected| expected.guardian);
        if case == Case::FirstAccess && guardian.is_some() && !enough.guardian {
            return Err(PinError::GuardianNeeded);
        }
        let way = match case {
            Case::FirstAccess => PinWay::First,
            _ => PinWay::Recovered,
        };
        Ok(Way {
            way,
            enough: Some(enough),
        })
    }
}

const fn matter<'a>(
    call: &'a SetPin,
    typing: &Typing,
    phones: &'a [KnownPhone],
    case: Case,
    settings: &'a Settings,
    now: Instant,
) -> Matter<'a> {
    Matter {
        case,
        party: &call.party,
        content: call.first.content.as_slice(),
        phone_key: typing.first.origin.phone_key,
        phones,
        approval: call.approval.as_ref(),
        settings,
        now,
    }
}

/// A PIN is replaced without the present one only for a recovery that was opened here, that the
/// content names, and that has neither ended nor run out.
async fn is_open(
    tx: &Tx<'_>,
    call: &SetPin,
    typing: &Typing,
    now: Instant,
) -> Result<(), PinError> {
    let id = call.approval.as_ref().ok_or(PinError::ProofInvalid)?;
    let named = typing.first.confirmed.reference == Reference::Approval(id.clone());
    match recovery::find(tx, id).await? {
        Recovery::Open(open) if named && open.party == call.party && now < open.expires_at => {
            Ok(())
        }
        _ => Err(PinError::ProofInvalid),
    }
}

async fn spend_all(
    tx: &Tx<'_>,
    call: &SetPin,
    typing: &Typing,
    key: &str,
    now: Instant,
) -> Result<(), PinError> {
    let entries = [
        Some(&typing.first),
        Some(&typing.second),
        typing.present.as_ref(),
    ];
    for typed in entries.into_iter().flatten() {
        let bound = typed.bound(&call.party);
        number::spend(tx, &typed.number, &bound, now, key).await?;
    }
    Ok(())
}

/// Stores the step, unless it is the one that is stored.
async fn keep(
    tx: &Tx<'_>,
    slot: Slot<'_>,
    (request, call, typing): (Hash, &SetPin, &Typing),
    (earlier, step): (&Option<Step>, &Step),
    now: Instant,
) -> Result<(), PinError> {
    match earlier {
        Some(earlier) if earlier == step => Ok(()),
        Some(_) => answer::go_on(tx, slot, step, None).await,
        None => {
            let head = Head {
                request,
                party: &call.party,
                channel: typing.first.origin.channel,
                device: &typing.first.origin.device,
                typed_at: typing.first.time,
                now,
            };
            answer::insert(tx, slot, &head, step).await
        }
    }
}
