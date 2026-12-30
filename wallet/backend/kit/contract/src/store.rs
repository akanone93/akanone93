// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database that an implementation of an interface needs from its caller, and the changes
//! that a caller hands in.

use core::future::{Future, ready};

use kit_errors::Failure;

/// The types with which a caller lends its database to an implementation: a context to read or
/// to act, and an open transaction to write. A module that is implemented with `kit-db` names
/// [`DbStore`]; a fake takes any store, so that its suite runs without a database and the same
/// fake can stand in for the module inside a real transaction.
pub trait Store: Send + Sync + 'static {
    /// What an operation that reads or acts gets.
    type Context: Send;
    /// What an operation that writes gets: the open transaction of its caller, so that both
    /// change something together or not at all.
    type Transaction<'env>: Send;
}

/// No database: for fakes that are asked alone.
#[derive(Clone, Copy, Debug)]
pub struct NoStore;

impl Store for NoStore {
    type Context = ();
    type Transaction<'env> = ();
}

/// The database of `kit-db`.
#[cfg(feature = "database")]
#[derive(Clone, Copy, Debug)]
pub struct DbStore;

#[cfg(feature = "database")]
impl Store for DbStore {
    type Context = kit_db::Context;
    type Transaction<'env> = kit_db::Tx<'env>;
}

/// The changes of a caller that become final together with the answer of an operation that acts,
/// for example the new state of a movement together with its posting (`commit_with` in the
/// documents). The caller cannot hold a transaction then, so the implementation runs them in
/// the transaction in which it stores the answer.
///
/// `()` stands for no changes. A closure is not enough: the changes are asked for again when the
/// transaction is repeated, and after a crash with the same key.
pub trait CommitWith<S: Store, A>: Send + Sync {
    /// Makes the changes. They run once for each key, only with an answer, and leave nothing
    /// behind if they or the transaction fail.
    ///
    /// # Errors
    /// A failure takes the whole transaction back, the answer included.
    fn commit(
        &self,
        tx: &mut S::Transaction<'_>,
        answer: &A,
    ) -> impl Future<Output = Result<(), Failure>> + Send;
}

impl<S: Store, A> CommitWith<S, A> for () {
    fn commit(
        &self,
        _: &mut S::Transaction<'_>,
        _: &A,
    ) -> impl Future<Output = Result<(), Failure>> + Send {
        ready(Ok(()))
    }
}

/// A store in which a fake can run the changes of its caller.
#[cfg(feature = "fake")]
pub trait Commits: Store {
    /// Runs the changes in a transaction of their own.
    fn commit<A: Sync, W: CommitWith<Self, A>>(
        ctx: &mut Self::Context,
        answer: &A,
        with: &W,
    ) -> impl Future<Output = Result<(), Failure>> + Send
    where
        Self: Sized;
}

#[cfg(feature = "fake")]
impl Commits for NoStore {
    fn commit<A: Sync, W: CommitWith<Self, A>>(
        ctx: &mut Self::Context,
        answer: &A,
        with: &W,
    ) -> impl Future<Output = Result<(), Failure>> + Send {
        with.commit(ctx, answer)
    }
}

/// Why the changes of a caller did not become final.
#[cfg(all(feature = "fake", feature = "database"))]
enum Undone {
    /// The database has failed.
    Database(kit_db::DbError),
    /// The caller has refused.
    Caller(Failure),
}

#[cfg(all(feature = "fake", feature = "database"))]
impl From<kit_db::DbError> for Undone {
    fn from(error: kit_db::DbError) -> Self {
        Self::Database(error)
    }
}

#[cfg(all(feature = "fake", feature = "database"))]
impl Commits for DbStore {
    async fn commit<A: Sync, W: CommitWith<Self, A>>(
        ctx: &mut Self::Context,
        answer: &A,
        with: &W,
    ) -> Result<(), Failure> {
        let cause = kit_db::Cause::operation("fake.Commit");
        let done = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { with.commit(tx, answer).await.map_err(Undone::Caller) })
        });
        done.await.map_err(|undone| match undone {
            Undone::Database(error) => Failure::internal(error),
            Undone::Caller(failure) => failure,
        })
    }
}
