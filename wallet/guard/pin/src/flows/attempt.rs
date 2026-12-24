// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attempts: each is stored as wrong before the PIN is compared, and only then judged.

use proofs::{Instant, PartyId};

use crate::rules::count::{Barred, Count, State};
use crate::service::PinService;
use crate::settings::Settings;
use crate::store::answer::{self, Attempt, Refused, Slot, Step};
use crate::store::person::{self, Signal, Verifier};
use crate::store::{ODD_ROW, Tx, lock_person};
use crate::{Guard, KeyService, PinError, Source};

/// Counts an attempt, or says why no PIN is compared now. Both are the next step of the call.
pub(super) async fn count(
    tx: &Tx<'_>,
    party: &PartyId,
    verifier: &Verifier,
    settings: &Settings,
    now: Instant,
) -> Result<Step, PinError> {
    let counted = match verifier.count.attempt(now, settings) {
        Ok(counted) => counted,
        Err(Barred::Waiting(until)) => return Ok(Step::Refused(Refused::Wait(until))),
        Err(Barred::Locked) => return Ok(Step::Refused(Refused::Locked)),
        Err(Barred::Ended) => return Err(PinError::NotSet),
    };
    person::set_count(tx, party, &counted, verifier.round).await?;
    Ok(Step::Counted(Attempt {
        round: verifier.round,
        tries: counted.tries,
    }))
}

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Takes an attempt back whose PIN was not compared. The call can be repeated and is then
    /// counted anew. If this fails as well, then the attempt stays counted.
    pub(super) async fn give_back(
        &self,
        slot: Slot<'_>,
        party: &PartyId,
        (attempt, settings): (Attempt, &Settings),
    ) -> Result<(), PinError> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, party).await?;
        let present = answer::find(&tx, slot).await?.map(|answer| answer.step);
        if present != Some(Step::Counted(attempt)) {
            return Ok(());
        }
        let verifier = person::verifier(&tx, party).await?.ok_or(ODD_ROW)?;
        if verifier.round == attempt.round && verifier.count.state != State::Ended {
            let count = verifier.count.take_back(attempt.tries, settings);
            person::set_count(&tx, party, &count, verifier.round).await?;
        }
        answer::go_on(&tx, slot, &Step::TakenBack, None).await?;
        Ok(tx.commit().await?)
    }
}

/// Judges a wrong PIN: the attempt stays counted.
pub(super) async fn wrong(
    tx: &Tx<'_>,
    slot: Slot<'_>,
    party: &PartyId,
    verifier: &Verifier,
    settings: &Settings,
    now: Instant,
) -> Result<Refused, PinError> {
    let left = settings.max_attempts().saturating_sub(verifier.count.tries);
    let refused = Refused::Wrong(left);
    answer::go_on(tx, slot, &Step::Refused(refused), Some(false)).await?;
    if verifier.count.state == State::Locked {
        person::signal(tx, Signal::PinLocked, party, now).await?;
    }
    Ok(refused)
}

/// Begins the count again after a right PIN, unless another one has done so since. The answer
/// of the call must have been stored before.
pub(super) async fn begin_again(
    tx: &Tx<'_>,
    party: &PartyId,
    verifier: &Verifier,
    attempt: Attempt,
) -> Result<(), PinError> {
    if verifier.round == attempt.round {
        let round = verifier.round.checked_add(1).ok_or(ODD_ROW)?;
        person::set_count(tx, party, &Count::START, round).await?;
    }
    Ok(())
}
