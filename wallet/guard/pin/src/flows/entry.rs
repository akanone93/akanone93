// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Opening an envelope and comparing everything in it with the call.

use std::sync::Arc;

use proofs::{Hash, Instant, PartyId, PinChannel, PinPurpose, Shown, SignedBytes, Text, Word as _};

use crate::content::Confirmed;
use crate::envelope::{Closed, Opened, Place, open};
use crate::request::{Entry, Maker};
use crate::service::PinService;
use crate::store::number::Bound;
use crate::{Guard, KeyService, Missing, Pin, PinError, Source};

/// Where an entry was made, after the proof of it was checked.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Origin {
    pub(super) channel: PinChannel,
    /// The device, or the session on USSD.
    pub(super) device: Text,
    /// None on USSD.
    pub(super) phone_key: Option<Hash>,
}

/// An entry that fits its call.
pub(super) struct Typed {
    /// It can be shared with a slow computation and is overwritten when the last holder ends.
    pub(super) pin: Arc<Pin>,
    pub(super) confirmed: Confirmed,
    pub(super) signed_hash: Hash,
    pub(super) number: [u8; 32],
    pub(super) time: Instant,
    pub(super) origin: Origin,
}

impl Typed {
    pub(super) const fn purpose(&self) -> PinPurpose {
        self.confirmed.purpose()
    }

    /// What its one-time number must have been given out for.
    pub(super) const fn bound<'a>(&self, party: &'a PartyId) -> Bound<'a> {
        Bound {
            party: Some(party),
            purpose: self.purpose(),
            signed_hash: self.signed_hash,
        }
    }
}

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Opens the envelope and refuses one whose purpose, person, phone, session or hash is not
    /// that of the call. The PIN is not compared with anything here.
    pub(super) async fn open_entry(
        &self,
        party: &PartyId,
        entry: &Entry,
        now: Instant,
    ) -> Result<Typed, PinError> {
        let confirmed = Confirmed::read(&entry.content).ok_or(PinError::EnvelopeInvalid)?;
        let place = Place {
            cell: &self.setup.cell,
            env: self.setup.env,
            keys: &self.setup.envelope_keys,
            now,
        };
        let opened =
            open(&entry.envelope, &place, &self.keys)
                .await
                .map_err(|closed| match closed {
                    Closed::Invalid => PinError::EnvelopeInvalid,
                    Closed::NotAvailable => PinError::NotAvailable(Missing::KeyService),
                })?;
        let origin = self
            .origin(entry, &opened, now)
            .ok_or(PinError::EnvelopeInvalid)?;
        let signed_hash = self.signed(&entry.content, &entry.shown).hash();
        let fits = Shown::read(&entry.shown).is_ok()
            && opened.purpose == confirmed.purpose()
            && opened.signed_hash == signed_hash
            && opened.party.as_ref().is_none_or(|sealed| sealed == party)
            && confirmed
                .phone
                .is_none_or(|keys| Some(keys.phone_key) == origin.phone_key);
        if !fits {
            return Err(PinError::EnvelopeInvalid);
        }
        Ok(Typed {
            pin: Arc::new(opened.pin),
            confirmed,
            signed_hash,
            number: opened.number,
            time: opened.time,
            origin,
        })
    }

    /// The bytes that a phone signs for this content.
    pub(super) fn signed(&self, content: &[u8], shown: &[u8]) -> SignedBytes {
        SignedBytes::new(&self.setup.cell, content, shown)
    }

    /// The phone key of the call must stand in the envelope. A session must be named by the
    /// gateway, in a statement over exactly this envelope; the one-time number inside keeps the
    /// statement from being used twice.
    fn origin(&self, entry: &Entry, opened: &Opened, now: Instant) -> Option<Origin> {
        match &entry.maker {
            Maker::Phone { device, phone_key } => (opened.device.as_str() == phone_key.write())
                .then(|| Origin {
                    channel: PinChannel::App,
                    device: device.clone(),
                    phone_key: Some(*phone_key),
                }),
            Maker::Ussd { input } => {
                let statement = self.gateway_statement(input, now).ok()?;
                // A second use is refused by the one-time number inside the envelope that it names.
                let usage = statement.entry().entered();
                let statement = statement.use_once(usage).ok()?;
                let session = opened.device.clone();
                let input = statement.body();
                input.proves_secret(&session, &entry.envelope).ok()?;
                Some(Origin {
                    channel: PinChannel::Ussd,
                    device: session,
                    phone_key: None,
                })
            }
        }
    }
}
