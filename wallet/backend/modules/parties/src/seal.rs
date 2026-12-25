// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Encryption of personal values, the keyed hashes of the look-ups and the short memory of
//! opened keys (PTY-010, PTY-011, PTY-014, PTY-015).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;
use kit_db::At;
use kit_ids::{Clock, PartyId};

use crate::keys::{DataKey, KeyKind, KeyRefused, KeyService};
use crate::{Fault, PartyError};

/// The longest time for which an opened key may be kept (`party.dataKeyCache`).
const MAX_CACHE: Duration = Duration::from_secs(300);
/// The most keys kept in memory.
const MAX_KEPT: usize = 10_000;

struct Kept {
    wrapped: Vec<u8>,
    key: Arc<DataKey>,
    until: At,
}

pub(crate) const fn unavailable() -> Fault {
    Fault::Refused(PartyError::KeyServiceUnavailable)
}

/// Opens keys and seals values.
pub(crate) struct Sealer {
    service: Arc<dyn KeyService>,
    lookup: hmac::Key,
    clock: Arc<dyn Clock>,
    cache_for: Duration,
    timeout: Duration,
    kept: Mutex<BTreeMap<(PartyId, KeyKind), Kept>>,
}

/// The additional data: a value opens only for its party, table and column.
fn bound(party: PartyId, place: &str) -> Aad<Vec<u8>> {
    Aad::from(format!("{party}|{place}").into_bytes())
}

impl Sealer {
    pub(crate) fn new(
        service: Arc<dyn KeyService>,
        lookup: &[u8; 32],
        clock: Arc<dyn Clock>,
        cache_for: Duration,
        timeout: Duration,
    ) -> Self {
        Self {
            service,
            lookup: hmac::Key::new(hmac::HMAC_SHA256, lookup),
            clock,
            cache_for: cache_for.min(MAX_CACHE),
            timeout,
            kept: Mutex::default(),
        }
    }

    pub(crate) fn service(&self) -> &dyn KeyService {
        &*self.service
    }

    /// Waits no longer than `party.keyTimeout` for the key service.
    pub(crate) async fn ask<T>(
        &self,
        answer: impl Future<Output = Result<T, KeyRefused>>,
    ) -> Result<T, Fault> {
        match tokio::time::timeout(self.timeout, answer).await {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(KeyRefused)) | Err(_) => Err(unavailable()),
        }
    }

    /// The key behind this wrapped form. The wrapped form is read from the database for
    /// every use, so the key of an erased party is never found here.
    pub(crate) async fn open(
        &self,
        party: PartyId,
        kind: KeyKind,
        wrapped: &[u8],
    ) -> Result<Arc<DataKey>, Fault> {
        let now = At(self.clock.now());
        if let Some(kept) = self.lock().get(&(party, kind))
            && kept.wrapped == wrapped
            && now < kept.until
        {
            return Ok(Arc::clone(&kept.key));
        }
        let key = Arc::new(self.ask(self.service.open(party, kind, wrapped)).await?);
        let mut all = self.lock();
        all.retain(|_, kept| now < kept.until);
        if all.len() < MAX_KEPT && !self.cache_for.is_zero() {
            let kept = Kept {
                wrapped: wrapped.to_vec(),
                key: Arc::clone(&key),
                until: now.later(self.cache_for),
            };
            all.insert((party, kind), kept);
        }
        Ok(key)
    }

    /// The parties whose keys are in memory now.
    pub(crate) fn cached(&self) -> Vec<PartyId> {
        let mut parties: Vec<_> = self.lock().keys().map(|(party, _)| *party).collect();
        parties.dedup();
        parties
    }

    pub(crate) fn forget(&self, party: PartyId) {
        self.lock().retain(|(kept, _), _| *kept != party);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<(PartyId, KeyKind), Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The keyed hash of the parts of a value under the label of its kind.
    pub(crate) fn hash(&self, parts: &[&str]) -> Vec<u8> {
        let mut context = hmac::Context::with_key(&self.lookup);
        for part in parts {
            context.update(&part.len().to_be_bytes());
            context.update(part.as_bytes());
        }
        context.sign().as_ref().to_vec()
    }
}

fn cipher(key: &DataKey) -> Result<RandomizedNonceKey, Fault> {
    RandomizedNonceKey::new(&AES_256_GCM, &*key.0).map_err(|_| Fault::Damaged("key"))
}

/// Encrypts a value for one place of one party: nonce, ciphertext and tag.
pub(crate) fn seal(
    key: &DataKey,
    party: PartyId,
    place: &str,
    value: &str,
) -> Result<Vec<u8>, Fault> {
    let mut sealed = value.as_bytes().to_vec();
    let nonce = cipher(key)?
        .seal_in_place_append_tag(bound(party, place), &mut sealed)
        .map_err(|_| Fault::Damaged("value"))?;
    let mut out = nonce.as_ref().to_vec();
    out.append(&mut sealed);
    Ok(out)
}

/// Decrypts a value. One that was moved from another party or column does not open.
pub(crate) fn unseal(
    key: &DataKey,
    party: PartyId,
    place: &str,
    stored: &[u8],
) -> Result<String, Fault> {
    let damaged = || Fault::Damaged("sealed value");
    let (nonce, sealed) = stored.split_first_chunk::<12>().ok_or_else(damaged)?;
    let mut open = sealed.to_vec();
    let plain = cipher(key)?
        .open_in_place(
            Nonce::assume_unique_for_key(*nonce),
            bound(party, place),
            &mut open,
        )
        .map_err(|_| damaged())?;
    String::from_utf8(plain.to_vec()).map_err(|_| damaged())
}
