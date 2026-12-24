// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One-time numbers, and the removal of what is over.

use proofs::Instant;

use crate::request::KEPT;
use crate::service::PinService;
use crate::store::number::{self, Bound};
use crate::store::{self, lists};
use crate::{GetNumber, Guard, KeyService, Missing, Number, PinError, Source};

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Gives a one-time number for a person, a purpose and a hash, with the public key for the
    /// envelope. The number is good once and for nothing else.
    ///
    /// # Errors
    /// [`PinError::ReducedService`] while the cell is closed, [`PinError::NotAvailable`] without
    /// a key that may be given out.
    pub async fn get_number(&self, call: &GetNumber) -> Result<Number, PinError> {
        let now = self.source.now()?;
        let keys = self.setup.envelope_keys.iter();
        let key = keys
            .filter(|key| key.from <= now && now < key.until)
            .max_by_key(|key| key.from)
            .ok_or(PinError::NotAvailable(Missing::KeyService))?;
        let mut number = [0; 32];
        self.source.fill(&mut number)?;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        if lists::level(&tx, now).await? == proofs::ServiceLevel::Closed {
            return Err(PinError::ReducedService);
        }
        let life = lists::settings(&tx).await?.challenge_lifetime();
        let expires_at = later(now, life)?.min(key.until);
        let bound = Bound {
            party: call.party.as_ref(),
            purpose: call.purpose,
            signed_hash: call.signed_hash,
        };
        number::insert(&tx, &number, &bound, expires_at).await?;
        tx.commit().await?;
        Ok(Number {
            number,
            expires_at,
            public_key: key.document.clone(),
        })
    }

    /// Removes numbers that have ended, and answers after the time in which a call may be
    /// repeated. Returns how many rows went.
    ///
    /// # Errors
    /// [`PinError::NotAvailable`].
    pub async fn clean(&self) -> Result<u64, PinError> {
        let now = self.source.now()?;
        let kept = now.as_millis().saturating_sub(KEPT);
        let kept = Instant::from_millis(kept).map_err(|_| PinError::NotAvailable(Missing::Machine));
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        let gone = store::clean(&tx, now, kept?).await?;
        tx.commit().await?;
        Ok(gone)
    }
}

/// An instant so many milliseconds later.
pub(super) fn later(now: Instant, millis: u64) -> Result<Instant, PinError> {
    now.as_millis()
        .checked_add(millis)
        .and_then(|later| Instant::from_millis(later).ok())
        .ok_or(PinError::NotAvailable(Missing::Machine))
}
