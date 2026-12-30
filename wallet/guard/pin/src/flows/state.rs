// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The state of a PIN, and the end of a PIN or a phone.

use proofs::{Hash, PartyId};

use crate::request::{PinState, StateOfPin};
use crate::rules::count::{Barred, Count, State};
use crate::service::PinService;
use crate::store::{lists, lock_person, person, phone};
use crate::{Guard, KeyService, PinError, Source};

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// The state of a PIN without any secret.
    ///
    /// # Errors
    /// [`PinError::NotAvailable`].
    pub async fn get_state(&self, party: &PartyId) -> Result<StateOfPin, PinError> {
        let now = self.source.now()?;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        let Some(verifier) = person::verifier(&tx, party).await? else {
            return Ok(StateOfPin {
                state: PinState::NotSet,
                attempts_left: None,
                wait_until: None,
                set: None,
            });
        };
        let settings = lists::settings(&tx).await?;
        let (state, wait_until) = match verifier.count.admits(now) {
            Ok(()) => (PinState::Active, None),
            Err(Barred::Waiting(until)) => (PinState::Waiting, Some(until)),
            Err(Barred::Locked) => (PinState::Locked, None),
            Err(Barred::Ended) => (PinState::Ended, None),
        };
        let tries = verifier.count.tries;
        Ok(StateOfPin {
            state,
            attempts_left: match state {
                PinState::Active | PinState::Waiting => {
                    Some(settings.max_attempts().saturating_sub(tries))
                }
                PinState::Locked => Some(0),
                PinState::NotSet | PinState::Ended => None,
            },
            wait_until,
            set: Some((verifier.set_at, verifier.way)),
        })
    }

    /// Ends the PIN of a person whose access was closed. After it no PIN of the person is
    /// right until a new one is set with a full set of proofs.
    ///
    /// # Errors
    /// [`PinError::NotAvailable`].
    pub async fn end_pin(&self, party: &PartyId) -> Result<PinState, PinError> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, party).await?;
        let Some(verifier) = person::verifier(&tx, party).await? else {
            return Ok(PinState::NotSet);
        };
        if verifier.count.state != State::Ended {
            let ended = Count {
                state: State::Ended,
                wait_until: None,
                ..verifier.count
            };
            person::set_count(&tx, party, &ended, verifier.round).await?;
            tx.commit().await?;
        }
        Ok(PinState::Ended)
    }

    /// Ends a known phone. Its signatures count for nothing after it. Returns its key also when
    /// it was not known, so that the call can be repeated.
    ///
    /// # Errors
    /// [`PinError::NotAvailable`].
    pub async fn end_phone(&self, party: &PartyId, phone_key: Hash) -> Result<Hash, PinError> {
        let now = self.source.now()?;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, party).await?;
        phone::end(&tx, party, phone_key, now).await?;
        tx.commit().await?;
        Ok(phone_key)
    }
}
