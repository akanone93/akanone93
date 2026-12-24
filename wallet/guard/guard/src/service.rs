// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of the guard over its database (`modules/guard.md` §6).

mod operations;
mod permit;

use core::future::Future;

use deadpool_postgres::Pool;
use proofs::{Hash, Instant, Text};

pub use operations::{Operation, Record};

use crate::home::Home;

/// The time of the instance.
pub trait Clock: Send + Sync {
    /// The present moment.
    fn now(&self) -> Instant;
}

/// The key service of the guard. The private key stays in it.
pub trait Signer: Send + Sync {
    /// The ID of the key.
    fn key_id(&self) -> &Text;

    /// The ES256 signature of these bytes; nothing where the service cannot sign now.
    fn sign(&self, bytes: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send;
}

/// A permit as it is answered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Signed {
    /// Its ID, `prm_…`.
    pub id: String,
    /// The signed statement.
    pub statement: String,
    /// Hash of the statement.
    pub hash: Hash,
}

/// One instance of the guard. All that instances share is the database.
pub struct Guard<S, C> {
    pool: Pool,
    home: Home,
    signer: S,
    clock: C,
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// An instance. The pool signs in as `wallet_guard`.
    #[must_use]
    pub const fn new(pool: Pool, home: Home, signer: S, clock: C) -> Self {
        Self {
            pool,
            home,
            signer,
            clock,
        }
    }
}
