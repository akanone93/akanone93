// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The waiting time of a recovery, on the clock of this service, and the persons who have money
//! before their first PIN.

use proofs::{ApprovalId, Instant, PartyId};

use super::number::later;
use crate::service::PinService;
use crate::store::recovery::{self, End, Open, Recovery};
use crate::store::{lists, lock_person, phone};
use crate::{Guard, KeyService, PinError, Source};

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Starts the waiting time of a recovery and returns its end. A repeat gives the same end.
    /// A new recovery stops an earlier one of the same person.
    ///
    /// # Errors
    /// [`PinError::KeyReused`] if the ID belongs to another person, [`PinError::ProofInvalid`]
    /// if the recovery has ended, [`PinError::NotAvailable`].
    pub async fn open_recovery(
        &self,
        id: &ApprovalId,
        party: &PartyId,
    ) -> Result<Instant, PinError> {
        let now = self.source.now()?;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, party).await?;
        match recovery::find(&tx, id).await? {
            Recovery::Open(open) if open.party == *party => return Ok(open.wait_until),
            Recovery::Open(_) => return Err(PinError::KeyReused),
            Recovery::Ended => return Err(PinError::ProofInvalid),
            Recovery::Unknown => {}
        }
        let settings = lists::settings(&tx).await?;
        let open = Open {
            party: party.clone(),
            wait_until: later(now, settings.recovery_wait())?,
            expires_at: later(now, settings.recovery_lifetime())?,
        };
        recovery::open(&tx, id, &open, now).await?;
        tx.commit().await?;
        Ok(open.wait_until)
    }

    /// Ends a recovery for good: its proofs set no PIN any more. A recovery that this service
    /// does not know can then not be opened later either.
    ///
    /// # Errors
    /// [`PinError::NotAvailable`].
    pub async fn stop_recovery(&self, id: &ApprovalId) -> Result<(), PinError> {
        let now = self.source.now()?;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        let party = match recovery::find(&tx, id).await? {
            Recovery::Ended => return Ok(()),
            Recovery::Open(open) => Some(open.party),
            Recovery::Unknown => None,
        };
        recovery::end(&tx, id, party.as_ref(), End::Stopped, now).await?;
        Ok(tx.commit().await?)
    }

    /// Enters a person who has money before the first PIN. The first PIN then needs a full set
    /// of proofs, and for a child the evidence of the guardian.
    ///
    /// # Errors
    /// [`PinError::KeyReused`] if the person was entered with another guardian.
    pub async fn expect_person(
        &self,
        party: &PartyId,
        guardian: Option<&PartyId>,
    ) -> Result<(), PinError> {
        let now = self.source.now()?;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, party).await?;
        if !phone::expect(&tx, party, guardian, now).await? {
            let earlier = phone::expected(&tx, party).await?;
            let same = earlier.is_some_and(|earlier| earlier.guardian.as_ref() == guardian);
            return if same {
                Ok(())
            } else {
                Err(PinError::KeyReused)
            };
        }
        Ok(tx.commit().await?)
    }
}
