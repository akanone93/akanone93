// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Transactions that change data.

use std::collections::BTreeSet;

use crate::cause::open_cause;
use crate::context::{at_most_one, rows, statement};
use crate::session::{Session, State};
use crate::{Cause, Context, DbError, Kind, Params, Query, RowId};

/// How often a transaction is done again after a serialisation error or a deadlock.
const REPEATS: u8 = 3;

impl Context {
    /// Does the work in one transaction and completes it, or changes nothing.
    ///
    /// The work is done again, at most three times, after a serialisation error or a deadlock;
    /// it must therefore have no effect besides its statements. A transaction that is dropped,
    /// fails, runs out of time or goes on after a failed statement is rolled back.
    ///
    /// # Errors
    /// Those of the work, and every `DbError` of the connection. Only `OutcomeUnknown` leaves
    /// open whether the change stands.
    pub async fn transaction<T, E, F>(&mut self, cause: Cause, mut work: F) -> Result<T, E>
    where
        F: AsyncFnMut(&mut Tx<'_>) -> Result<T, E>,
        E: From<DbError>,
    {
        for _ in 0..=REPEATS {
            if let Some(value) = self.attempt(&cause, &mut work).await? {
                return Ok(value);
            }
        }
        Err(DbError::Contention.into())
    }

    /// One attempt. `None` means that nothing was changed and that the work may be done again.
    async fn attempt<T, E, F>(&mut self, cause: &Cause, work: &mut F) -> Result<Option<T>, E>
    where
        F: AsyncFnMut(&mut Tx<'_>) -> Result<T, E>,
        E: From<DbError>,
    {
        let deadline = self.deadline;
        let mut lease = self.database.lease(deadline).await?;
        let limits = self.database.limits();
        let begin = Session::begin(lease.client()?, false, limits, deadline);
        let session = deadline.limit(begin).await??;
        let opened = open_cause(&session, &self.database, &self.request, cause);
        let id = deadline.limit(opened).await??;
        let mut tx = Tx {
            session,
            cause: id,
            locks: Locks::default(),
        };
        let result = deadline.limit(work(&mut tx)).await?;

        let session = tx.into_session();
        let (reusable, ended) = match (session.state(), result) {
            (State::Clean, Ok(value)) => match session.complete(deadline, id).await {
                Ok(()) => (true, Ok(Some(value))),
                Err(error) if error.is_repeatable() => (false, Ok(None)),
                Err(error) => (false, Err(error.into())),
            },
            (state, result) => (
                session.roll_back(deadline).await.is_ok(),
                refusal(state, result),
            ),
        };
        if reusable {
            lease.give_back();
        }
        ended
    }
}

/// What the caller hears of an attempt that was taken back.
fn refusal<T, E: From<DbError>>(state: State, result: Result<T, E>) -> Result<Option<T>, E> {
    match (state, result) {
        (State::Failed { repeatable: true }, _) => Ok(None),
        (_, Err(error)) => Err(error),
        (_, Ok(_)) => Err(DbError::Spoiled.into()),
    }
}

/// An open transaction with its cause. Every statement runs as the role of its module.
pub struct Tx<'a> {
    session: Session<'a>,
    cause: RowId,
    locks: Locks,
}

impl<'a> Tx<'a> {
    fn into_session(self) -> Session<'a> {
        self.session
    }

    /// The cause that every row of this transaction carries.
    #[must_use]
    pub fn cause(&self) -> RowId {
        self.cause
    }

    /// Runs a changing query without an answer and returns how many rows it touched.
    ///
    /// # Errors
    /// Every `DbError` of the statement. After an error the transaction cannot be completed.
    pub async fn run<Q: Query<Row = ()>>(&mut self, params: Q::Params<'_>) -> Result<u64, DbError> {
        const {
            assert!(
                matches!(Q::KIND, Kind::Write),
                "only a changing query can be run here"
            );
        }
        let values = params.list();
        self.session
            .count(&statement::<Q>(Q::MODULE.write_role(), &values))
            .await
    }

    /// The one row of the answer, or `None`.
    ///
    /// # Errors
    /// `Form` for more than one row, and every `DbError` of the statement.
    pub async fn optional<Q: Query>(
        &mut self,
        params: Q::Params<'_>,
    ) -> Result<Option<Q::Row>, DbError> {
        let row = at_most_one::<Q>(self.all::<Q>(params).await?);
        if row.is_err() {
            self.session.spoil();
        }
        row
    }

    /// Every row of the answer.
    ///
    /// # Errors
    /// Every `DbError` of the statement.
    pub async fn all<Q: Query>(&mut self, params: Q::Params<'_>) -> Result<Vec<Q::Row>, DbError> {
        const {
            assert!(
                !matches!(Q::KIND, Kind::Lock(_)),
                "a locking query needs `lock`"
            );
        }
        rows::<Q>(&mut self.session, Q::MODULE.write_role(), &params).await
    }

    /// Locks the rows with these keys until the end of the transaction and returns those that
    /// exist, in the order of their keys. The order of the given keys does not matter.
    ///
    /// # Errors
    /// `LockOrder`, before anything is sent, if the transaction already holds a lock that comes
    /// later in the fixed order: by the number of the table, then by key. All rows of one table
    /// are therefore locked with one call, or in ascending order.
    pub async fn lock<Q>(&mut self, keys: &[RowId]) -> Result<Vec<Q::Row>, DbError>
    where
        Q: for<'k> Query<Params<'k> = (&'k [RowId],)>,
    {
        const {
            assert!(
                matches!(Q::KIND, Kind::Lock(_)),
                "only a locking query can lock"
            );
        }
        let Kind::Lock(table) = Q::KIND else {
            return Err(DbError::LockOrder);
        };
        let Some(keys) = self.locks.take(table, keys) else {
            self.session.spoil();
            return Err(DbError::LockOrder);
        };
        rows::<Q>(
            &mut self.session,
            Q::MODULE.write_role(),
            &(keys.as_slice(),),
        )
        .await
    }
}

/// The locks that a transaction holds, as pairs of table number and key.
#[derive(Default)]
struct Locks(BTreeSet<(u16, RowId)>);

impl Locks {
    /// The keys in ascending order, each once, or `None` if a new one comes before a held one.
    fn take(&mut self, table: u16, keys: &[RowId]) -> Option<Vec<RowId>> {
        let wanted: BTreeSet<RowId> = keys.iter().copied().collect();
        let last = self.0.last().copied();
        let in_order = |key: &RowId| {
            self.0.contains(&(table, *key)) || last.is_none_or(|last| (table, *key) > last)
        };
        if !wanted.iter().all(in_order) {
            return None;
        }
        self.0.extend(wanted.iter().map(|key| (table, *key)));
        Some(wanted.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(number: u8) -> RowId {
        RowId::new([number; 16])
    }

    // Verifies: ARC-023.
    #[test]
    fn keys_are_locked_in_ascending_order_whatever_the_caller_gives() {
        let mut locks = Locks::default();
        let taken = locks.take(1, &[key(9), key(2), key(9), key(5)]);
        assert_eq!(taken, Some(vec![key(2), key(5), key(9)]));
    }

    // Verifies: ARC-023.
    #[test]
    fn a_lock_that_comes_before_a_held_one_is_refused() {
        let mut locks = Locks::default();
        assert!(locks.take(2, &[key(5)]).is_some());
        assert_eq!(locks.take(2, &[key(4)]), None, "smaller key");
        assert_eq!(
            locks.take(2, &[key(4), key(6)]),
            None,
            "one smaller key among others"
        );
        assert_eq!(locks.take(1, &[key(9)]), None, "earlier table");
        assert_eq!(locks.take(2, &[key(5)]), Some(vec![key(5)]), "held already");
        assert_eq!(locks.take(2, &[key(6)]), Some(vec![key(6)]), "larger key");
        assert_eq!(locks.take(3, &[key(1)]), Some(vec![key(1)]), "later table");
    }
}
