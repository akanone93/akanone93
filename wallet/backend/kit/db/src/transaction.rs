// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Transactions that change data.

use std::future::poll_fn;
use std::marker::PhantomData;
use std::task::Poll;

use crate::cause::open_cause;
use crate::context::{Work, at_most_one, rows, statement};
use crate::order::{Locks, Table};
use crate::session::{Session, State, Statement};
use crate::{Cause, Context, DbError, Deadline, Kind, Params, Query, Request, RowId};

/// How often a transaction is done again after a serialisation error or a deadlock.
pub(crate) const REPEATS: u8 = 3;

impl Context {
    /// Does the work in one transaction and completes it, or changes nothing.
    ///
    /// The work is done again, at most three times, after a serialisation error or a deadlock;
    /// it must therefore have no effect besides its statements. A transaction that is dropped,
    /// fails, runs out of time or goes on after a failed statement is rolled back.
    ///
    /// The future cannot move between threads when the work borrows something from outside; the
    /// compiler does not allow it yet. [`transaction_boxed`](Self::transaction_boxed) can.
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
            let mut tx = self.open_writing(&cause).await?;
            let result = self.deadline.limit(work(&mut tx)).await?;
            if let Some(value) = tx.end(self.deadline, result).await? {
                return Ok(value);
            }
        }
        Err(DbError::Contention.into())
    }

    /// The same as [`transaction`](Self::transaction) for work that is written as
    /// `|tx| Box::pin(async move { … })`, in a future that can move between threads, as a
    /// server needs it.
    ///
    /// # Errors
    /// Those of the work, and every `DbError` of the connection. Only `OutcomeUnknown` leaves
    /// open whether the change stands.
    pub async fn transaction_boxed<'env, T, E, F>(
        &mut self,
        cause: Cause,
        mut work: F,
    ) -> Result<T, E>
    where
        F: for<'t> FnMut(&'t mut Tx<'env>) -> Work<'t, T, E> + Send,
        E: From<DbError>,
    {
        for _ in 0..=REPEATS {
            let mut tx = self.open_writing(&cause).await?;
            let result = self.deadline.limit(work(&mut tx)).await?;
            if let Some(value) = tx.end(self.deadline, result).await? {
                return Ok(value);
            }
        }
        Err(DbError::Contention.into())
    }

    /// The same work for several items at the same time, each in a transaction on a connection
    /// of its own; the results are in the order of the items, and one that fails says nothing
    /// of the others. For runs over many rows. The context stays borrowed until all have ended,
    /// so that no call to outside falls into one of them. Works that lock the same rows take
    /// them in one order.
    pub async fn transactions_boxed<'env, I, T, E, F>(
        &mut self,
        cause: Cause,
        items: Vec<I>,
        work: F,
    ) -> Vec<Result<T, E>>
    where
        I: Clone + Send + Sync,
        T: Send,
        F: for<'t> Fn(&'t mut Tx<'env>, I) -> Work<'t, T, E> + Sync,
        E: From<DbError> + Send,
    {
        let (this, cause, work) = (&*self, &cause, &work);
        let running = items.into_iter().map(|item| async move {
            for _ in 0..=REPEATS {
                let mut tx = this.open_writing(cause).await?;
                let result = this.deadline.limit(work(&mut tx, item.clone())).await?;
                if let Some(value) = tx.end(this.deadline, result).await? {
                    return Ok(value);
                }
            }
            Err(DbError::Contention.into())
        });
        together(running.collect()).await
    }

    /// Like [`transaction_boxed`](Self::transaction_boxed), but a first step decides inside the
    /// same transaction whether the work is still to be done. If it is not, nothing is changed.
    ///
    /// # Errors
    /// Those of [`transaction_boxed`](Self::transaction_boxed).
    pub async fn transaction_unless<'env, S, T, E, F>(
        &mut self,
        cause: Cause,
        first: &S,
        mut work: F,
    ) -> Result<Unless<T, S::Known>, E>
    where
        S: FirstStep,
        F: for<'t> FnMut(&'t mut Tx<'env>) -> Work<'t, T, E> + Send,
        E: From<DbError>,
    {
        for _ in 0..=REPEATS {
            let mut tx = self.open_writing(&cause).await?;
            match self.deadline.limit(first.decide(&mut tx)).await? {
                Ok(None) => {}
                Ok(Some(known)) => {
                    tx.take_back(self.deadline).await;
                    return Ok(Unless::Known(known));
                }
                Err(error) => match tx.end(self.deadline, Err::<T, _>(error)).await {
                    Err(error) => return Err(error.into()),
                    Ok(_) => continue,
                },
            }
            let result = self.deadline.limit(work(&mut tx)).await?;
            if let Some(value) = tx.end(self.deadline, result).await? {
                return Ok(Unless::Done(value));
            }
        }
        Err(DbError::Contention.into())
    }

    pub(crate) async fn open_writing<'env>(&self, cause: &Cause) -> Result<Tx<'env>, DbError> {
        let session = self.begin(false).await?;
        let opened = open_cause(&session, &self.database, &self.request, cause);
        let cause = self.deadline.limit(opened).await??;
        Ok(Tx {
            session,
            cause,
            request: self.request.clone(),
            locks: Locks::default(),
            environment: PhantomData,
        })
    }
}

/// The step of a transaction that decides whether its work is still to be done, for example
/// because an event was handled before or a job belongs to somebody else.
pub trait FirstStep: Sync {
    /// What is known when there is nothing left to do.
    type Known: Send;

    /// Notes the work as done, or answers what is known about it.
    fn decide(
        &self,
        tx: &mut Tx<'_>,
    ) -> impl Future<Output = Result<Option<Self::Known>, DbError>> + Send;
}

/// The result of a transaction with a first step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unless<T, K> {
    /// The work was done.
    Done(T),
    /// There was nothing to do; nothing was changed.
    Known(K),
}

/// An open transaction with its cause. Every statement runs as the role of its module. `'env` is
/// the lifetime of what the work may borrow from outside.
pub struct Tx<'env> {
    pub(crate) session: Session,
    cause: RowId,
    request: Request,
    locks: Locks,
    environment: PhantomData<&'env ()>,
}

impl Tx<'_> {
    /// Completes the transaction or takes it back. `None` means that nothing was changed and
    /// that the work may be done again.
    pub(crate) async fn end<T, E: From<DbError>>(
        self,
        deadline: Deadline,
        result: Result<T, E>,
    ) -> Result<Option<T>, E> {
        match (self.session.state(), result) {
            (State::Clean, Ok(value)) => match self.session.complete(deadline, self.cause).await {
                Ok(()) => Ok(Some(value)),
                Err(error) if error.is_repeatable() => Ok(None),
                Err(error) => Err(error.into()),
            },
            (state, result) => {
                self.session.roll_back(deadline).await;
                match (state, result) {
                    (State::Failed { repeatable: true }, _) => Ok(None),
                    (_, Err(error)) => Err(error),
                    (_, Ok(_)) => Err(DbError::Spoiled.into()),
                }
            }
        }
    }

    /// Takes everything back.
    pub(crate) async fn take_back(self, deadline: Deadline) {
        self.session.roll_back(deadline).await;
    }

    /// Runs a statement of this crate that belongs to a module.
    pub(crate) async fn raw(
        &mut self,
        wanted: &Statement<'_>,
    ) -> Result<Vec<tokio_postgres::Row>, DbError> {
        self.session.rows(wanted).await
    }

    /// The request that is being worked on.
    #[must_use]
    pub fn request(&self) -> &Request {
        &self.request
    }

    /// The cause that every row of this transaction carries.
    #[must_use]
    pub fn cause(&self) -> RowId {
        self.cause
    }

    /// Goes on only for the present holder of the work. For a former one the transaction cannot
    /// be completed any more, also when its work passes the error over.
    ///
    /// # Errors
    /// `Replaced`.
    pub fn only_if(&mut self, holds: bool) -> Result<(), DbError> {
        if holds {
            Ok(())
        } else {
            self.session.spoil();
            Err(DbError::Replaced)
        }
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
                matches!(Q::KIND, Kind::Read | Kind::Write),
                "a locking query needs `lock` or `take`"
            );
        }
        rows::<Q>(&mut self.session, Q::MODULE.write_role(), &params).await
    }

    /// Locks the rows with these keys until the end of the transaction and returns those that
    /// exist, in the order of their keys. The order of the given keys does not matter.
    ///
    /// # Errors
    /// `LockOrder`, before anything is sent, if the transaction already holds a lock that comes
    /// later in the fixed order: by module, number of the table, then key. All rows of one table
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
        let Some(keys) = self.locks.take(Table::new(Q::MODULE, table), keys) else {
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

    /// Changes rows that nobody else holds and returns them. It waits for no row, but others
    /// wait for these, so nothing may be locked before.
    ///
    /// # Errors
    /// `LockOrder`, before anything is sent, if the transaction already holds a lock.
    pub async fn take<Q: Query>(&mut self, params: Q::Params<'_>) -> Result<Vec<Q::Row>, DbError> {
        const {
            assert!(
                matches!(Q::KIND, Kind::Take),
                "only a taking query can take"
            );
        }
        if !self.locks.are_none() {
            self.session.spoil();
            return Err(DbError::LockOrder);
        }
        rows::<Q>(&mut self.session, Q::MODULE.write_role(), &params).await
    }
}

/// Waits for all of them at once; the results are in their order.
async fn together<R>(works: Vec<impl Future<Output = R>>) -> Vec<R> {
    let mut waiting: Vec<_> = works.into_iter().map(|w| Some(Box::pin(w))).collect();
    let mut done: Vec<Option<R>> = waiting.iter().map(|_| None).collect();
    poll_fn(|polled| {
        for (work, result) in waiting.iter_mut().zip(&mut done) {
            if let Some(running) = work
                && let Poll::Ready(value) = running.as_mut().poll(polled)
            {
                *result = Some(value);
                *work = None;
            }
        }
        if waiting.iter().all(Option::is_none) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    done.into_iter().flatten().collect()
}
