// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of the guard over its database (`modules/guard.md` §6).

mod keys;
mod lifts;
mod operations;
mod permit;
mod policy;
mod releases;
mod staff;

use core::future::Future;

use deadpool_postgres::{Object, Pool, Transaction};
use proofs::{Hash, Instant, Text};

pub use keys::Enrolment;
pub use lifts::lift_content;
pub use operations::{Operation, Record};
pub use policy::policy_reference;
pub use releases::ReleaseChange;

use crate::home::Home;
use crate::refusal::GuardError;
use crate::store::{self, Fault};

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

    /// A transaction that changes a register, at the head of the chain: no permit is stored and
    /// no other change is made while it runs. With it the time of the change. Nothing is added
    /// while the clock is behind the last decision.
    async fn adding<'a>(
        &self,
        client: &'a mut Object,
    ) -> Result<(Transaction<'a>, Instant), GuardError> {
        let transaction = client.transaction().await.map_err(Fault::from)?;
        let last = store::hold(&*transaction).await?;
        let now = self.clock.now();
        if now < last {
            return Err(GuardError::GuardUnavailable);
        }
        Ok((transaction, now))
    }

    /// As [`Guard::adding`], for what only takes away: it is never refused for the clock.
    async fn taking<'a>(
        &self,
        client: &'a mut Object,
    ) -> Result<(Transaction<'a>, Instant), GuardError> {
        let transaction = client.transaction().await.map_err(Fault::from)?;
        let last = store::hold(&*transaction).await?;
        Ok((transaction, self.clock.now().max(last)))
    }
}
