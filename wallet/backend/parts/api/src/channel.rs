// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The channel keys (`PLT-072`): a new one every 24 h, accepted 48 h, then destroyed in memory
//! and in the store.

use std::time::Duration;

use kit_ids::Instant;
use zeroize::Zeroizing;

use crate::sealed::key_id;

/// How long a key is the one that is published.
pub const USED: Duration = Duration::from_hours(24);
/// How long a key opens calls.
pub const ACCEPTED: Duration = Duration::from_hours(48);

/// A channel key as the key service keeps it.
pub struct Material {
    /// When it was made, in milliseconds.
    pub created: i64,
    /// The private key, 32 bytes.
    pub private: Zeroizing<Vec<u8>>,
    /// The public key, 65 bytes.
    pub public: Vec<u8>,
}

impl core::fmt::Debug for Material {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Material(created {})", self.created)
    }
}

/// The key service, as far as `api` needs it. All instances see the same keys.
pub trait KeyService: Send + Sync {
    /// Makes, stores and returns a new key.
    fn make(&self, now: Instant) -> Option<Material>;
    /// The keys that are stored.
    fn kept(&self) -> Option<Vec<Material>>;
    /// Destroys the key with this ID in the store.
    fn destroy(&self, id: [u8; 8]) -> bool;
    /// The next number of a key document: higher than every one before.
    fn next_number(&self) -> Option<u64>;
}

/// What a turn could not do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnFault {
    /// The store could not be read, or a new key not be made.
    Service,
    /// A key that has ended is still in the store; it is gone from memory.
    NotDestroyed,
}

/// How far ahead the clock of the instance that made a key may be.
const AHEAD: i64 = 60_000;

/// Whether the key is at least this old.
fn older(material: &Material, now: Instant, span: Duration) -> bool {
    let span = i64::try_from(span.as_millis()).unwrap_or(0);
    now.unix_millis().saturating_sub(material.created) >= span
}

fn accepted(material: &Material, now: Instant) -> bool {
    let early = material.created > now.unix_millis().saturating_add(AHEAD);
    !early && !older(material, now, ACCEPTED)
}

/// The keys in memory.
#[derive(Default)]
pub struct Ring {
    keys: Vec<Material>,
}

impl Ring {
    /// Takes over the stored keys, destroys the ended ones and makes a new one when the newest
    /// is 24 h old. To be run at start and then often.
    ///
    /// # Errors
    /// See [`TurnFault`]. An ended key is out of memory in every case.
    pub fn turn(&mut self, service: &dyn KeyService, now: Instant) -> Result<(), TurnFault> {
        self.keys.retain(|key| accepted(key, now));
        let stored = service.kept().ok_or(TurnFault::Service)?;
        // A key from the future is not used and also not destroyed.
        let (ended, live): (Vec<_>, Vec<_>) = stored
            .into_iter()
            .partition(|key| older(key, now, ACCEPTED));
        self.keys = live.into_iter().filter(|key| accepted(key, now)).collect();
        self.keys.sort_by_key(|key| key.created);
        let mut all = true;
        for key in ended {
            all &= service.destroy(key_id(&key.public));
        }
        if self.current(now).is_none() {
            let made = service.make(now).ok_or(TurnFault::Service)?;
            self.keys.push(made);
        }
        if all {
            Ok(())
        } else {
            Err(TurnFault::NotDestroyed)
        }
    }

    /// The key with this ID, if it still opens calls.
    #[must_use]
    pub fn find(&self, id: [u8; 8], now: Instant) -> Option<&Material> {
        let named = |key: &&Material| key_id(&key.public) == id && accepted(key, now);
        self.keys.iter().find(named)
    }

    /// The newest key that is younger than 24 h: the one to publish.
    #[must_use]
    pub fn current(&self, now: Instant) -> Option<&Material> {
        let young = |key: &&Material| accepted(key, now) && !older(key, now, USED);
        self.keys.iter().rev().find(young)
    }
}
