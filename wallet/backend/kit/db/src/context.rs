// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The context of one request: how long it may take, who asks, and the only door to the database.

use crate::session::{Session, State, Statement};
use crate::{Database, DbError, Deadline, Digest, FromRow, Kind, Params, Query, Trace};

/// Who asks: a party ID, a staff ID or the name of a part. Never a name or number of a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal(String);

impl Principal {
    /// Reads an ID of lower-case letters, digits, `_` and `-` that starts with a letter, at most
    /// 64 characters long. Refuses everything else, so also every phone number.
    ///
    /// # Errors
    /// `Unexpected` with the code of a wrong value.
    pub fn parse(text: &str) -> Result<Self, DbError> {
        let known = |sign: char| {
            sign.is_ascii_lowercase() || sign.is_ascii_digit() || matches!(sign, '_' | '-')
        };
        if text.starts_with(|sign: char| sign.is_ascii_lowercase())
            && text.len() <= 64
            && text.chars().all(known)
        {
            Ok(Self(text.to_owned()))
        } else {
            Err(DbError::Unexpected {
                code: "22023".to_owned(),
            })
        }
    }

    /// The ID as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The request that is being worked on, as it stands in every cause.
#[derive(Debug, Clone)]
pub struct Request {
    /// The trace ID.
    pub trace: Trace,
    /// The hash of the content of the request.
    pub hash: Digest,
    /// Who asks.
    pub principal: Principal,
}

/// What belongs to one request. It has no `Clone`: a transaction borrows it for its whole
/// duration, and calls to other parts need it, so a call to outside within an open transaction
/// does not compile.
pub struct Context {
    pub(crate) database: Database,
    pub(crate) deadline: Deadline,
    pub(crate) request: Request,
}

impl Context {
    /// The context of a request that may use this database until the deadline.
    #[must_use]
    pub fn new(database: &Database, deadline: Deadline, request: Request) -> Self {
        Self {
            database: database.clone(),
            deadline,
            request,
        }
    }

    /// The moment until which the caller waits.
    #[must_use]
    pub fn deadline(&self) -> Deadline {
        self.deadline
    }

    /// The request that is being worked on.
    #[must_use]
    pub fn request(&self) -> &Request {
        &self.request
    }

    /// Reads from the primary database, so that a caller always sees the own last change. The
    /// server refuses every change. Each query sees the state of its own moment.
    ///
    /// # Errors
    /// Those of the work, and every `DbError` of the connection.
    pub async fn read<T, E, F>(&mut self, mut work: F) -> Result<T, E>
    where
        F: AsyncFnMut(&mut Rx<'_>) -> Result<T, E>,
        E: From<DbError>,
    {
        let deadline = self.deadline;
        let mut lease = self.database.lease(deadline).await?;
        let limits = self.database.limits();
        let begin = Session::begin(lease.client()?, true, limits, deadline);
        let mut rx = Rx {
            session: deadline.limit(begin).await??,
        };
        let result = deadline.limit(work(&mut rx)).await?;
        let session = rx.into_session();
        let failed = session.state() != State::Clean;
        if session.roll_back(deadline).await.is_ok() {
            lease.give_back();
        }
        match result {
            Ok(_) if failed => Err(DbError::Spoiled.into()),
            other => other,
        }
    }
}

/// An open transaction that only reads, with the reading role of each module.
pub struct Rx<'a> {
    session: Session<'a>,
}

impl<'a> Rx<'a> {
    fn into_session(self) -> Session<'a> {
        self.session
    }

    /// The one row of the answer, or `None`.
    ///
    /// # Errors
    /// `Form` for more than one row, and every `DbError` of the statement.
    pub async fn optional<Q: Query>(
        &mut self,
        params: Q::Params<'_>,
    ) -> Result<Option<Q::Row>, DbError> {
        at_most_one::<Q>(self.all::<Q>(params).await?)
    }

    /// Every row of the answer; the query itself has a limit.
    ///
    /// # Errors
    /// Every `DbError` of the statement.
    pub async fn all<Q: Query>(&mut self, params: Q::Params<'_>) -> Result<Vec<Q::Row>, DbError> {
        const {
            assert!(
                matches!(Q::KIND, Kind::Read),
                "only a reading query can be run here"
            );
        }
        rows::<Q>(&mut self.session, Q::MODULE.read_role(), &params).await
    }
}

pub(crate) fn at_most_one<Q: Query>(mut rows: Vec<Q::Row>) -> Result<Option<Q::Row>, DbError> {
    let row = rows.pop();
    if rows.is_empty() {
        Ok(row)
    } else {
        Err(DbError::Form { query: Q::NAME })
    }
}

pub(crate) async fn rows<Q: Query>(
    session: &mut Session<'_>,
    role: &'static str,
    params: &Q::Params<'_>,
) -> Result<Vec<Q::Row>, DbError> {
    let rows = session.rows(&statement::<Q>(role, &params.list())).await?;
    let read = |row| Q::Row::read(row).map_err(|_| DbError::Form { query: Q::NAME });
    let answer = rows.iter().map(read).collect();
    if matches!(answer, Err(DbError::Form { .. })) {
        session.spoil();
    }
    answer
}

pub(crate) fn statement<'a, Q: Query>(
    role: &'static str,
    values: &'a [&'a (dyn tokio_postgres::types::ToSql + Sync)],
) -> Statement<'a> {
    Statement {
        name: Q::NAME,
        role,
        sql: Q::SQL,
        fits: <Q::Params<'static>>::accepts,
        values,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: PRF-011.
    #[test]
    fn a_principal_is_an_id_and_never_a_number_or_name() {
        for id in ["pty_01jgxk", "stf_9", "worker"] {
            assert_eq!(Principal::parse(id).unwrap().as_str(), id);
        }
        for text in [
            "",
            "+12025550147",
            "2025550147",
            "Ada Lovelace",
            "a b",
            &"a".repeat(65),
        ] {
            assert!(Principal::parse(text).is_err(), "{text}");
        }
    }
}
