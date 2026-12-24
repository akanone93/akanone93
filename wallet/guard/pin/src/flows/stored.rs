// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The form in which a PIN is stored: Argon2id with a salt of its own, then HMAC-SHA-256 with a
//! key inside the key service. A copy of the database allows no guessing.

use std::sync::Arc;

use proofs::{PartyId, Text, Word as _};
use subtle::ConstantTimeEq as _;
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use zeroize::Zeroizing;

use crate::argon2id::{Cost, argon2id};
use crate::request::TURN;
use crate::service::PinService;
use crate::store::person::Stored;
use crate::{Guard, KeyService, Missing, Pin, PinError, Source};

/// 19 MiB of memory and 2 passes: the least that the requirement allows.
const COST: Cost = Cost {
    memory: 19 * 1024,
    passes: 2,
};
const DOMAIN: &[u8] = b"wallet pin verifier 1\0";

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Whether the PIN is the stored one, in a time that does not depend on the answer.
    pub(super) async fn is_stored(
        &self,
        party: &PartyId,
        pin: &Arc<Pin>,
        stored: &Stored,
    ) -> Result<bool, PinError> {
        let mac = self.mac(party, pin, stored.salt, &stored.key).await?;
        Ok(mac.ct_eq(&stored.mac).into())
    }

    /// The stored form with a new salt and the newest key.
    pub(super) async fn store_form(
        &self,
        party: &PartyId,
        pin: &Arc<Pin>,
    ) -> Result<Stored, PinError> {
        let mut salt = [0; 16];
        self.source.fill(&mut salt)?;
        self.bound_to_newest(party, pin, salt).await
    }

    /// The stored form with this salt and the newest key.
    pub(super) async fn bound_to_newest(
        &self,
        party: &PartyId,
        pin: &Arc<Pin>,
        salt: [u8; 16],
    ) -> Result<Stored, PinError> {
        let key = self.setup.verifier_key.clone();
        let mac = self.mac(party, pin, salt, &key).await?;
        Ok(Stored { salt, mac, key })
    }

    /// The work of a comparison where none takes place, so that the time of the answer does not
    /// say whether the person is known or the PIN is locked. Nothing hangs on its result.
    pub(super) async fn work_anyway(&self, party: &PartyId, pin: &Arc<Pin>) {
        let key = self.setup.verifier_key.clone();
        self.mac(party, pin, [0; 16], &key).await.ok();
    }

    async fn mac(
        &self,
        party: &PartyId,
        pin: &Arc<Pin>,
        salt: [u8; 16],
        key: &Text,
    ) -> Result<[u8; 32], PinError> {
        let slow = {
            let busy = PinError::NotAvailable(Missing::Machine);
            let turn = timeout(TURN, self.turns.acquire()).await;
            let _turn = turn.map_err(|_| busy)?.map_err(|_| busy)?;
            let pin = Arc::clone(pin);
            let slow = spawn_blocking(move || argon2id(pin.digits(), &salt, COST));
            slow.await.map_err(|_| busy)?
        };
        let person = party.write();
        let fields = [DOMAIN, person.as_bytes(), &[0], &salt, slow.as_slice()];
        let input = Zeroizing::new(fields.concat());
        Ok(self.keys.keyed_hash(key, &input).await?)
    }
}
