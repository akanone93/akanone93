// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One open transaction on one connection: time-outs, roles and what became of each statement.

use std::time::Duration;

use deadpool_postgres::{ClientWrapper, Transaction};
use tokio_postgres::types::{ToSql, Type};
use tokio_postgres::{IsolationLevel, Row};

use crate::error::is_certain;
use crate::{DbError, Deadline, Limits, RowId};

const SET_LIMITS: &str = include_str!("../queries/set_limits.sql");
const TAKE_ROLE: &str = include_str!("../queries/take_role.sql");

/// What is known about the transaction. The server turns the completion of a failed transaction
/// into a silent roll-back, therefore every failure is remembered here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// Every statement has succeeded.
    Clean,
    /// A statement was sent and its result was not awaited.
    Running,
    /// A statement has failed.
    Failed {
        /// Whether the transaction may succeed when it is done again.
        repeatable: bool,
    },
}

/// One statement as the session needs it.
pub(crate) struct Statement<'a> {
    pub(crate) name: &'static str,
    pub(crate) role: &'static str,
    pub(crate) sql: &'static str,
    pub(crate) fits: fn(&[Type]) -> bool,
    pub(crate) values: &'a [&'a (dyn ToSql + Sync)],
}

pub(crate) struct Session<'a> {
    inner: Transaction<'a>,
    role: Option<&'static str>,
    state: State,
}

/// A time-out for the server. Zero would mean no limit, so it is never less than 1 ms.
fn milliseconds(time: Duration) -> String {
    time.as_millis().max(1).to_string()
}

impl<'a> Session<'a> {
    pub(crate) async fn begin(
        client: &'a mut ClientWrapper,
        reads_only: bool,
        limits: Limits,
        deadline: Deadline,
    ) -> Result<Self, DbError> {
        let inner = client
            .build_transaction()
            .isolation_level(IsolationLevel::ReadCommitted)
            .read_only(reads_only)
            .start()
            .await?;
        let left = deadline.remaining()?;
        let statement = inner.prepare_cached(SET_LIMITS).await?;
        let values: [&(dyn ToSql + Sync); 3] = [
            &milliseconds(limits.statement.min(left)),
            &milliseconds(limits.lock_wait.min(left)),
            &milliseconds(left),
        ];
        inner.query(&statement, &values).await?;
        Ok(Self {
            inner,
            role: None,
            state: State::Clean,
        })
    }

    pub(crate) fn state(&self) -> State {
        self.state
    }

    /// Refuses every further statement and the completion.
    pub(crate) fn spoil(&mut self) {
        self.state = State::Failed { repeatable: false };
    }

    /// The transaction itself, for the statements of this crate that belong to no module.
    pub(crate) fn raw(&self) -> &Transaction<'a> {
        &self.inner
    }

    pub(crate) async fn take_role(&mut self, role: &'static str) -> Result<(), DbError> {
        if self.role != Some(role) {
            let statement = self.inner.prepare_cached(TAKE_ROLE).await?;
            self.inner.query(&statement, &[&role]).await?;
            self.role = Some(role);
        }
        Ok(())
    }

    /// Runs a statement as the role of its module and returns its rows.
    pub(crate) async fn rows(&mut self, wanted: &Statement<'_>) -> Result<Vec<Row>, DbError> {
        self.start()?;
        let result = async {
            let statement = self.prepare(wanted).await?;
            Ok(self.inner.query(&statement, wanted.values).await?)
        }
        .await;
        self.settle(result)
    }

    /// Runs a statement as the role of its module and returns how many rows it touched.
    pub(crate) async fn count(&mut self, wanted: &Statement<'_>) -> Result<u64, DbError> {
        self.start()?;
        let result = async {
            let statement = self.prepare(wanted).await?;
            Ok(self.inner.execute(&statement, wanted.values).await?)
        }
        .await;
        self.settle(result)
    }

    async fn prepare(
        &mut self,
        wanted: &Statement<'_>,
    ) -> Result<tokio_postgres::Statement, DbError> {
        self.take_role(wanted.role).await?;
        let statement = self.inner.prepare_cached(wanted.sql).await?;
        if (wanted.fits)(statement.params()) {
            Ok(statement)
        } else {
            Err(DbError::Form { query: wanted.name })
        }
    }

    fn start(&mut self) -> Result<(), DbError> {
        if self.state != State::Clean {
            return Err(DbError::Spoiled);
        }
        self.state = State::Running;
        Ok(())
    }

    fn settle<T>(&mut self, result: Result<T, DbError>) -> Result<T, DbError> {
        self.state = match &result {
            Ok(_) => State::Clean,
            Err(error) => State::Failed {
                repeatable: error.is_repeatable(),
            },
        };
        result
    }

    /// Takes everything back. An error means that the connection must not be used again; the
    /// server then rolls back when it is closed.
    pub(crate) async fn roll_back(self, deadline: Deadline) -> Result<(), DbError> {
        if self.state == State::Running {
            return Err(DbError::Spoiled);
        }
        Ok(deadline.limit(self.inner.rollback()).await??)
    }

    /// Completes a transaction that changed data. Whatever is not a clear answer of the server
    /// leaves the outcome open.
    pub(crate) async fn complete(self, deadline: Deadline, cause: RowId) -> Result<(), DbError> {
        if self.state != State::Clean {
            return Err(DbError::Spoiled);
        }
        deadline.remaining()?;
        match deadline.limit(self.inner.commit()).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) if is_certain(&error) => Err(error.into()),
            Ok(Err(_)) | Err(_) => Err(DbError::OutcomeUnknown { cause }),
        }
    }
}
