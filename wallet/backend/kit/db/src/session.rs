// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One open transaction on one connection: time-outs, roles and what became of each statement.

use std::time::Duration;

use deadpool_postgres::ClientWrapper;
use tokio_postgres::Row;
use tokio_postgres::types::{ToSql, Type};

use crate::database::Lease;
use crate::error::is_certain;
use crate::{DbError, Deadline, Limits, RowId};

const BEGIN: &str = "BEGIN ISOLATION LEVEL READ COMMITTED READ WRITE";
const BEGIN_READING: &str = "BEGIN ISOLATION LEVEL READ COMMITTED READ ONLY";
const SET_LIMITS: &str = include_str!("../queries/set_limits.sql");
const TAKE_ROLE: &str = include_str!("../queries/take_role.sql");
const SEAL_PROOF: &str = include_str!("../queries/seal_proof.sql");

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

/// An open transaction and the connection that it alone uses. When it is dropped before its end,
/// the connection is closed and the server rolls back.
pub(crate) struct Session {
    lease: Lease,
    role: Option<&'static str>,
    state: State,
}

/// A time-out for the server. Zero would mean no limit, so it is never less than 1 ms.
pub(crate) fn milliseconds(time: Duration) -> String {
    time.as_millis().max(1).to_string()
}

impl Session {
    pub(crate) async fn begin(
        lease: Lease,
        reads_only: bool,
        limits: Limits,
        deadline: Deadline,
    ) -> Result<Self, DbError> {
        let client = lease.client()?;
        client
            .batch_execute(if reads_only { BEGIN_READING } else { BEGIN })
            .await?;
        let left = deadline.remaining()?;
        let statement = client.prepare_cached(SET_LIMITS).await?;
        let values: [&(dyn ToSql + Sync); 3] = [
            &milliseconds(limits.statement.min(left)),
            &milliseconds(limits.lock_wait.min(left)),
            &milliseconds(left),
        ];
        client.query(&statement, &values).await?;
        Ok(Self {
            lease,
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

    /// The connection, for the statements of this crate that belong to no module.
    pub(crate) fn raw(&self) -> Result<&ClientWrapper, DbError> {
        self.lease.client()
    }

    pub(crate) async fn take_role(&mut self, role: &'static str) -> Result<(), DbError> {
        if self.role != Some(role) {
            let client = self.raw()?;
            let statement = client.prepare_cached(TAKE_ROLE).await?;
            client.query(&statement, &[&role]).await?;
            self.role = Some(role);
        }
        Ok(())
    }

    /// Hands over a sealed proof as the signed-in part itself, not as the role of a module.
    pub(crate) async fn seal_proof(
        &mut self,
        movement: RowId,
        sealed: &[u8],
    ) -> Result<(), DbError> {
        self.start()?;
        let result = async {
            self.take_role("none").await?;
            let statement = self.raw()?.prepare_cached(SEAL_PROOF).await?;
            let values: [&(dyn ToSql + Sync); 2] = [&movement, &sealed];
            self.raw()?.execute(&statement, &values).await?;
            Ok(())
        }
        .await;
        self.settle(result)
    }

    /// Runs a statement as the role of its module and returns its rows.
    pub(crate) async fn rows(&mut self, wanted: &Statement<'_>) -> Result<Vec<Row>, DbError> {
        self.start()?;
        let result = async {
            let statement = self.prepare(wanted).await?;
            Ok(self.raw()?.query(&statement, wanted.values).await?)
        }
        .await;
        self.settle(result)
    }

    /// Runs a statement as the role of its module and returns how many rows it touched.
    pub(crate) async fn count(&mut self, wanted: &Statement<'_>) -> Result<u64, DbError> {
        self.start()?;
        let result = async {
            let statement = self.prepare(wanted).await?;
            Ok(self.raw()?.execute(&statement, wanted.values).await?)
        }
        .await;
        self.settle(result)
    }

    async fn prepare(
        &mut self,
        wanted: &Statement<'_>,
    ) -> Result<tokio_postgres::Statement, DbError> {
        self.take_role(wanted.role).await?;
        let statement = self.raw()?.prepare_cached(wanted.sql).await?;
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

    /// Takes everything back. The connection is used again only when the server has confirmed it
    /// in time; otherwise it is closed, which has the same effect.
    pub(crate) async fn roll_back(self, deadline: Deadline) {
        if self.state == State::Running {
            return;
        }
        let Ok(client) = self.raw() else {
            return;
        };
        if let Ok(Ok(())) = deadline.limit(client.batch_execute("ROLLBACK")).await {
            self.lease.give_back();
        }
    }

    /// Completes a transaction that changed data. Whatever is not a clear answer of the server
    /// leaves the outcome open.
    pub(crate) async fn complete(self, deadline: Deadline, cause: RowId) -> Result<(), DbError> {
        if self.state != State::Clean {
            return Err(DbError::Spoiled);
        }
        deadline.remaining()?;
        match deadline.limit(self.raw()?.batch_execute("COMMIT")).await {
            Ok(Ok(())) => {
                self.lease.give_back();
                Ok(())
            }
            Ok(Err(error)) if is_certain(&error) => Err(error.into()),
            Ok(Err(_)) | Err(_) => Err(DbError::OutcomeUnknown { cause }),
        }
    }
}
