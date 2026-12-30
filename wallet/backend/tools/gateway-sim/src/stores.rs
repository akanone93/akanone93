// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `api` shares between its instances, and the keys that others keep for it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use api::sealed::key_id;
use api::{KeyService, Material, Shared, Used};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use kit_contract::Assurance;
use kit_ids::Instant;
use proofs::Hash;
use rustls_keys::generate;
use zeroize::Zeroizing;

use crate::sure::{Sure as _, held, system};

type Ids = BTreeSet<(Used, Vec<u8>)>;
type Levels = BTreeMap<[u8; 32], (Assurance, i64)>;

/// The shared store in memory. A clone is the same store, seen by another instance.
#[derive(Clone, Default)]
pub struct MemoryShared {
    used: Arc<Mutex<Ids>>,
    levels: Arc<Mutex<Levels>>,
    /// Makes the store of used IDs unavailable.
    pub down: Arc<AtomicBool>,
}

impl Shared for MemoryShared {
    fn first_use(
        &self,
        kind: Used,
        id: &[u8],
        _until: i64,
    ) -> impl Future<Output = Option<bool>> + Send {
        let up = !self.down.load(Ordering::SeqCst);
        let first = up.then(|| held(&self.used).insert((kind, id.to_vec())));
        core::future::ready(first)
    }

    fn keep_level(&self, key: &Hash, level: Assurance, at: i64) -> impl Future<Output = ()> + Send {
        held(&self.levels).insert(*key.as_bytes(), (level, at));
        core::future::ready(())
    }

    fn last_level(&self, key: &Hash) -> impl Future<Output = Option<(Assurance, i64)>> + Send {
        let level = held(&self.levels).get(key.as_bytes()).copied();
        core::future::ready(level)
    }
}

struct Stored {
    created: i64,
    private: Vec<u8>,
    public: Vec<u8>,
}

/// The key service in memory.
#[derive(Default)]
pub struct MemoryKeys {
    keys: Mutex<Vec<Stored>>,
    number: AtomicU64,
    /// Makes destroying fail.
    pub keeps_all: AtomicBool,
}

impl MemoryKeys {
    /// The private keys that are still stored, with when they were made.
    #[must_use]
    pub fn stored(&self) -> Vec<(i64, Vec<u8>)> {
        let keys = held(&self.keys);
        keys.iter()
            .map(|k| (k.created, k.private.clone()))
            .collect()
    }
}

impl KeyService for MemoryKeys {
    fn make(&self, now: Instant) -> Option<Material> {
        let (private, public) = generate();
        let created = now.unix_millis();
        held(&self.keys).push(Stored {
            created,
            private: private.clone(),
            public: public.clone(),
        });
        Some(Material {
            created,
            private: Zeroizing::new(private),
            public,
        })
    }

    fn kept(&self) -> Option<Vec<Material>> {
        let keys = held(&self.keys);
        let material = |k: &Stored| Material {
            created: k.created,
            private: Zeroizing::new(k.private.clone()),
            public: k.public.clone(),
        };
        Some(keys.iter().map(material).collect())
    }

    fn destroy(&self, id: [u8; 8]) -> bool {
        if self.keeps_all.load(Ordering::SeqCst) {
            return false;
        }
        self.keys.lock().sure().retain(|k| key_id(&k.public) != id);
        true
    }

    fn next_number(&self) -> Option<u64> {
        self.number.fetch_add(1, Ordering::SeqCst).checked_add(1)
    }
}

mod rustls_keys {
    use crate::sure::Sure as _;
    use aws_lc_rs::agreement::{ECDH_P256, PrivateKey};
    use aws_lc_rs::encoding::{AsBigEndian, EcPrivateKeyBin};

    /// A key pair for HPKE: 32 and 65 bytes.
    pub(super) fn generate() -> (Vec<u8>, Vec<u8>) {
        let private = PrivateKey::generate(&ECDH_P256).sure();
        let public = private.compute_public_key().sure().as_ref().to_vec();
        let bytes: EcPrivateKeyBin<'_> = private.as_be_bytes().sure();
        (bytes.as_ref().to_vec(), public)
    }
}

/// A cell root key.
pub struct Root {
    /// Its name.
    pub name: String,
    key: EcdsaKeyPair,
}

impl Root {
    /// A fresh root with this name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            key: EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).sure(),
        }
    }

    /// The public key, 65 bytes.
    #[must_use]
    pub fn public(&self) -> Vec<u8> {
        self.key.public_key().as_ref().to_vec()
    }
}

impl api::Root for Root {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn sign(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let signed = self.key.sign(&system(), bytes).ok()?;
        Some(signed.as_ref().to_vec())
    }
}
