// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of the guard over its database (`modules/guard.md` §6).

mod keys;
mod lifts;
mod operations;
mod permit;
mod policy;
mod proven;
mod releases;
mod staff;
mod standing;

use core::future::Future;

use deadpool_postgres::{Object, Pool, Transaction};
use std::time::Duration;

use proofs::{Hash, Instant, Scope, Text, Word as _};

pub use keys::Enrolment;
pub use lifts::lift_content;
pub use operations::{Operation, Record};
pub use policy::policy_reference;
pub use releases::ReleaseChange;
pub use standing::{DestinationGrant, MandateGrant};

use crate::home::Home;
use crate::refusal::GuardError;
use crate::store;
use crate::store::journal::{self, Field};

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

/// How long one step on the database, the pool or the key service may take.
const DEADLINE: Duration = Duration::from_secs(4);

/// What does not end in time is refused; an open transaction is rolled back.
async fn within<T>(work: impl Future<Output = Result<T, GuardError>>) -> Result<T, GuardError> {
    tokio::time::timeout(DEADLINE, work)
        .await
        .unwrap_or(Err(GuardError::GuardUnavailable))
}

/// One instance of the guard. All that instances share is the database.
pub struct Guard<S, C> {
    pool: Pool,
    home: Home,
    signer: S,
    clock: C,
    proven: tokio::sync::Mutex<proven::Proven>,
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// An instance. The pool signs in as `wallet_guard`.
    #[must_use]
    pub fn new(pool: Pool, home: Home, signer: S, clock: C) -> Self {
        Self {
            pool,
            home,
            signer,
            clock,
            proven: tokio::sync::Mutex::default(),
        }
    }

    /// A transaction that changes a register, at the head of the chain: no permit is stored and
    /// no other change is made while it runs. With it the time of the change. Nothing is added
    /// while the clock is behind the last decision.
    async fn adding<'a>(
        &self,
        caller: &str,
        client: &'a mut Object,
    ) -> Result<(Transaction<'a>, Instant), GuardError> {
        let transaction = client.transaction().await?;
        let last = store::hold(&*transaction).await?;
        self.advance(&*transaction, &mut *self.proven.lock().await)
            .await?;
        let now = self.clock.now();
        let name = caller.rsplit('/').next().unwrap_or(caller);
        let stops = store::registers::stops(&*transaction, now).await?;
        if Text::read(name).is_ok_and(|name| stops.stopped(&Scope::Part(name), now)) {
            return Err(GuardError::Stopped);
        }
        if now < last {
            return Err(GuardError::GuardUnavailable);
        }
        Ok((transaction, now))
    }

    /// Adds the entry to the chain, seals the chain and commits the change.
    async fn entered(
        &self,
        transaction: Transaction<'_>,
        (register, name): (&str, &str),
        proof: &impl Field,
        adds: bool,
    ) -> Result<(), GuardError> {
        journal::note(&*transaction, register, name, proof).await?;
        self.seal(&*transaction, adds).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// As [`Guard::adding`], for what only takes away: it is never refused for the clock.
    async fn taking<'a>(
        &self,
        client: &'a mut Object,
    ) -> Result<(Transaction<'a>, Instant), GuardError> {
        let transaction = client.transaction().await?;
        let last = store::hold(&*transaction).await?;
        Ok((transaction, self.clock.now().max(last)))
    }
}
