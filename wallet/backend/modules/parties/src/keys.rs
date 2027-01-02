// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The key service: it makes, wraps and opens the data keys of parties and refuses above the
//! registered rates (PTY-018).

use core::future::{Future, ready};
use core::pin::Pin;
use core::sync::atomic::{AtomicU32, Ordering};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use kit_ids::{Clock, PartyId, Random};
use zeroize::Zeroizing;

/// Which of the two keys of a party.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeyKind {
    /// Names, phone numbers and email addresses.
    Contact,
    /// Everything else.
    Protected,
}

/// An unwrapped data key. It is wiped when dropped and is never shown.
pub struct DataKey(pub(crate) Zeroizing<[u8; 32]>);

/// Why the key service gives no key. It tells nothing about the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyRefused;

/// The answer of a key service.
pub type KeyFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, KeyRefused>> + Send + 'a>>;

/// The service that holds the master key of persons (K-08).
pub trait KeyService: Send + Sync {
    /// The version of the master key that wraps new keys.
    fn version(&self) -> i32;
    /// A new data key of the party, and its wrapped form.
    fn create(&self, party: PartyId, kind: KeyKind) -> KeyFuture<'_, (DataKey, Vec<u8>)>;
    /// Opens a wrapped key. Counted against the rate of its kind.
    fn open<'a>(
        &'a self,
        party: PartyId,
        kind: KeyKind,
        wrapped: &'a [u8],
    ) -> KeyFuture<'a, DataKey>;
    /// Wraps the same key with the current master key. No data key leaves the service.
    fn rewrap<'a>(
        &'a self,
        party: PartyId,
        kind: KeyKind,
        wrapped: &'a [u8],
    ) -> KeyFuture<'a, Vec<u8>>;
}

/// The keys opened in the present minute.
#[derive(Default)]
struct Window {
    minute: String,
    contact: u32,
    protected: u32,
}

/// A key service in the memory of this program, for one cell without a key device.
pub struct LocalKeys {
    masters: BTreeMap<i32, Zeroizing<[u8; 32]>>,
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
    contact_rate: AtomicU32,
    protected_rate: AtomicU32,
    window: Mutex<Window>,
}

fn master_cipher(master: &[u8; 32]) -> Result<RandomizedNonceKey, KeyRefused> {
    RandomizedNonceKey::new(&AES_256_GCM, master).map_err(|_| KeyRefused)
}

fn bound(party: PartyId, kind: KeyKind) -> Aad<Vec<u8>> {
    Aad::from(format!("party-key|{party}|{kind:?}").into_bytes())
}

impl LocalKeys {
    /// A service with these master keys by version and these rates for each minute.
    #[must_use]
    pub fn new(
        masters: BTreeMap<i32, Zeroizing<[u8; 32]>>,
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        contact_rate: u32,
        protected_rate: u32,
    ) -> Self {
        Self {
            masters,
            clock,
            random,
            contact_rate: AtomicU32::new(contact_rate),
            protected_rate: AtomicU32::new(protected_rate),
            window: Mutex::default(),
        }
    }

    /// Takes the rates of a new release. What was opened in this minute stays counted, so that a
    /// release never gives a second budget (`PTY-018`).
    pub fn set_rates(&self, contact: u32, protected: u32) {
        self.contact_rate.store(contact, Ordering::Relaxed);
        self.protected_rate.store(protected, Ordering::Relaxed);
    }

    fn count(&self, kind: KeyKind) -> Result<(), KeyRefused> {
        let now = self.clock.now().to_string();
        let minute = now.get(..16).ok_or(KeyRefused)?;
        let mut window = self.window.lock().unwrap_or_else(PoisonError::into_inner);
        if window.minute != minute {
            *window = Window {
                minute: minute.to_owned(),
                ..Window::default()
            };
        }
        let (used, rate) = match kind {
            KeyKind::Contact => (&mut window.contact, &self.contact_rate),
            KeyKind::Protected => (&mut window.protected, &self.protected_rate),
        };
        if *used >= rate.load(Ordering::Relaxed) {
            return Err(KeyRefused);
        }
        *used = used.saturating_add(1);
        Ok(())
    }

    fn wrap(&self, party: PartyId, kind: KeyKind, key: &[u8; 32]) -> Result<Vec<u8>, KeyRefused> {
        let (version, master) = self.masters.last_key_value().ok_or(KeyRefused)?;
        let mut sealed = key.to_vec();
        let nonce = master_cipher(master)?
            .seal_in_place_append_tag(bound(party, kind), &mut sealed)
            .map_err(|_| KeyRefused)?;
        let mut wrapped = version.to_be_bytes().to_vec();
        wrapped.extend_from_slice(nonce.as_ref());
        wrapped.append(&mut sealed);
        Ok(wrapped)
    }

    fn unwrap_key(
        &self,
        party: PartyId,
        kind: KeyKind,
        wrapped: &[u8],
    ) -> Result<DataKey, KeyRefused> {
        let (version, rest) = wrapped.split_first_chunk::<4>().ok_or(KeyRefused)?;
        let (nonce, sealed) = rest.split_first_chunk::<12>().ok_or(KeyRefused)?;
        let master = self
            .masters
            .get(&i32::from_be_bytes(*version))
            .ok_or(KeyRefused)?;
        let mut open = Zeroizing::new(sealed.to_vec());
        let plain = master_cipher(master)?
            .open_in_place(
                Nonce::assume_unique_for_key(*nonce),
                bound(party, kind),
                &mut open,
            )
            .map_err(|_| KeyRefused)?;
        let key = <[u8; 32]>::try_from(&*plain).map_err(|_| KeyRefused)?;
        Ok(DataKey(Zeroizing::new(key)))
    }

    fn made(&self, party: PartyId, kind: KeyKind) -> Result<(DataKey, Vec<u8>), KeyRefused> {
        let mut key = Zeroizing::new([0; 32]);
        self.random.fill(&mut *key);
        let wrapped = self.wrap(party, kind, &key)?;
        Ok((DataKey(key), wrapped))
    }
}

impl KeyService for LocalKeys {
    fn version(&self) -> i32 {
        self.masters
            .last_key_value()
            .map_or(0, |(version, _)| *version)
    }

    fn create(&self, party: PartyId, kind: KeyKind) -> KeyFuture<'_, (DataKey, Vec<u8>)> {
        Box::pin(ready(self.made(party, kind)))
    }

    fn open<'a>(
        &'a self,
        party: PartyId,
        kind: KeyKind,
        wrapped: &'a [u8],
    ) -> KeyFuture<'a, DataKey> {
        let opened = self
            .count(kind)
            .and_then(|()| self.unwrap_key(party, kind, wrapped));
        Box::pin(ready(opened))
    }

    fn rewrap<'a>(
        &'a self,
        party: PartyId,
        kind: KeyKind,
        wrapped: &'a [u8],
    ) -> KeyFuture<'a, Vec<u8>> {
        let again = self
            .unwrap_key(party, kind, wrapped)
            .and_then(|key| self.wrap(party, kind, &key.0));
        Box::pin(ready(again))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop")]

    use kit_ids::{SystemClock, SystemRandom};

    use super::*;

    // Verifies: PTY-018, SCR-037.
    #[test]
    fn a_new_rate_counts_what_this_minute_has_opened() {
        let keys = LocalKeys::new(
            BTreeMap::new(),
            Arc::new(SystemClock),
            Arc::new(SystemRandom),
            1,
            0,
        );
        // The minute is fixed by what the window says, so the clock may pass into the next one.
        let opened = |contact| {
            let minute = keys.clock.now().to_string().get(..16).unwrap().to_owned();
            *keys.window.lock().unwrap() = Window {
                minute,
                contact,
                protected: 0,
            };
            (keys.count(KeyKind::Contact), keys.count(KeyKind::Protected))
        };
        assert_eq!(opened(0), (Ok(()), Err(KeyRefused)));
        assert_eq!(opened(1), (Err(KeyRefused), Err(KeyRefused)));
        keys.set_rates(2, 1);
        assert_eq!(opened(1), (Ok(()), Ok(())));
        assert_eq!(opened(2), (Err(KeyRefused), Ok(())));
        keys.set_rates(1, 0);
        assert_eq!(opened(1), (Err(KeyRefused), Err(KeyRefused)));
    }
}
