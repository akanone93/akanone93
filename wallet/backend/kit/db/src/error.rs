// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The results of the database that are not a success.

use std::time::Duration;

use kit_errors::GeneralError;
use tokio_postgres::error::{Severity, SqlState};

use crate::RowId;

/// Which kind of rule of a table refused a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constraint {
    /// A value that must be unique exists already.
    Unique,
    /// A row that is referred to does not exist.
    Reference,
    /// A value is outside its bounds.
    Check,
    /// A value is missing.
    Missing,
    /// A row overlaps with another.
    Overlap,
}

/// Why the database did not do what was asked. Except for `OutcomeUnknown`, nothing was changed.
/// Holds codes and names of the schema only: messages of the server can repeat values of
/// customers, therefore they are never kept.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DbError {
    /// There is no connection, or it was lost before the transaction was completed.
    #[error("no connection to the database")]
    Unavailable,
    /// The deadline has passed or a statement took too long.
    #[error("the time for the work in the database is over")]
    TooLate,
    /// Another transaction held a row for too long.
    #[error("a row stayed locked by another transaction")]
    Locked,
    /// Every repeat met other transactions again.
    #[error("the transaction was repeated and met other transactions each time")]
    Contention,
    /// The connection was lost while the transaction was being completed. The change stands if,
    /// and only if, this cause exists.
    #[error("it is unknown whether the transaction was completed")]
    OutcomeUnknown {
        /// The cause that exists if the change was completed.
        cause: RowId,
    },
    /// A rule of a table refused a row.
    #[error("the rule {name:?} refused a row")]
    Refused {
        /// The kind of rule.
        kind: Constraint,
        /// The name of the rule, or of the column for a missing value.
        name: String,
    },
    /// Data was to be changed without a cause.
    #[error("change of data without a cause")]
    NoCause,
    /// A row named the cause of another transaction.
    #[error("a row names the cause of another transaction")]
    WrongCause,
    /// The table does not allow this kind of change.
    #[error("the table does not allow this kind of change")]
    NotAllowed,
    /// The role of the module has no right to do this.
    #[error("the role of the module has no right to do this")]
    NoRight,
    /// Rows were to be locked outside the fixed order. No statement was sent.
    #[error("rows were to be locked outside the fixed order")]
    LockOrder,
    /// The idempotency key was used by the same principal for the same operation with other
    /// content.
    #[error("the idempotency key was used with other content")]
    KeyReused,
    /// The first request with this idempotency key has not finished.
    #[error("the first request with this idempotency key is still running")]
    StillRunning,
    /// Somebody else has taken the work over; the transaction of the former holder is taken back.
    #[error("somebody else has taken the work over")]
    Replaced,
    /// The transaction went on after a statement that failed or was abandoned.
    #[error("the transaction went on after a failed statement")]
    Spoiled,
    /// The answer has other columns than the query declares.
    #[error("the answer to {query} does not have the declared form")]
    Form {
        /// The name of the query.
        query: &'static str,
    },
    /// The connection would not be encrypted.
    #[error("the connection to the database would not be encrypted")]
    Unprotected,
    /// A migration was refused.
    #[error("migration {number} refused: {finding}")]
    Migration {
        /// The number of the migration.
        number: i32,
        /// What is wrong, in names of the schema.
        finding: String,
    },
    /// The server answered with an error that no part expects.
    #[error("unexpected answer of the database, code {code}")]
    Unexpected {
        /// The five characters of the SQL state.
        code: String,
    },
}

/// When a caller that met a busy or unreachable database may ask again.
const ASK_AGAIN: Duration = Duration::from_secs(1);

impl DbError {
    /// The general error that a caller gets, for results that are no fault of the program.
    /// `None` for a fault, which is [`kit_errors::Failure::internal`], and for `OutcomeUnknown`:
    /// after it only a read with the same idempotency key tells what stands.
    #[must_use]
    pub fn general(&self) -> Option<GeneralError> {
        match self {
            Self::KeyReused => Some(GeneralError::KeyReused),
            Self::StillRunning => Some(GeneralError::StillRunning { after: ASK_AGAIN }),
            Self::Unavailable | Self::Locked | Self::Contention => {
                Some(GeneralError::DependencyUnavailable { after: ASK_AGAIN })
            }
            Self::TooLate => Some(GeneralError::DeadlineExceeded),
            Self::OutcomeUnknown { .. }
            | Self::Refused { .. }
            | Self::NoCause
            | Self::WrongCause
            | Self::NotAllowed
            | Self::NoRight
            | Self::LockOrder
            | Self::Replaced
            | Self::Spoiled
            | Self::Form { .. }
            | Self::Unprotected
            | Self::Migration { .. }
            | Self::Unexpected { .. } => None,
        }
    }

    /// Whether the whole transaction may succeed when it is done again.
    pub(crate) fn is_repeatable(&self) -> bool {
        matches!(self, Self::Contention)
    }

    fn refused(kind: Constraint, name: Option<&str>) -> Self {
        Self::Refused {
            kind,
            name: name.unwrap_or_default().to_owned(),
        }
    }
}

/// Whether the server itself said that the transaction ended without effect. Anything else that
/// happens while a transaction is being completed leaves its outcome open.
pub(crate) fn is_certain(error: &tokio_postgres::Error) -> bool {
    error
        .as_db_error()
        .is_some_and(|answer| answer.parsed_severity() == Some(Severity::Error))
}

impl From<tokio_postgres::Error> for DbError {
    fn from(error: tokio_postgres::Error) -> Self {
        let Some(answer) = error.as_db_error() else {
            let source = std::error::Error::source(&error);
            let lost = error.is_closed()
                || source.is_some_and(<dyn std::error::Error>::is::<std::io::Error>);
            // Without an answer of the server, what remains is a value that did not fit its
            // type, or a failure of the encryption.
            return if lost {
                Self::Unavailable
            } else {
                Self::Unexpected {
                    code: "client".to_owned(),
                }
            };
        };
        if matches!(
            answer.parsed_severity(),
            Some(Severity::Fatal | Severity::Panic)
        ) {
            return match answer.code().code() {
                "25P04" => Self::TooLate,
                "28000" | "28P01" | "3D000" => Self::NoRight,
                _ => Self::Unavailable,
            };
        }
        let constraint = answer.constraint();
        match answer.code() {
            code if *code == SqlState::T_R_SERIALIZATION_FAILURE
                || *code == SqlState::T_R_DEADLOCK_DETECTED =>
            {
                Self::Contention
            }
            code if *code == SqlState::LOCK_NOT_AVAILABLE => Self::Locked,
            code if *code == SqlState::QUERY_CANCELED => Self::TooLate,
            code if *code == SqlState::INSUFFICIENT_PRIVILEGE => Self::NoRight,
            code if *code == SqlState::IN_FAILED_SQL_TRANSACTION => Self::Spoiled,
            code if *code == SqlState::UNIQUE_VIOLATION => {
                Self::refused(Constraint::Unique, constraint)
            }
            code if *code == SqlState::FOREIGN_KEY_VIOLATION => {
                Self::refused(Constraint::Reference, constraint)
            }
            code if *code == SqlState::CHECK_VIOLATION => {
                Self::refused(Constraint::Check, constraint)
            }
            code if *code == SqlState::NOT_NULL_VIOLATION => {
                Self::refused(Constraint::Missing, answer.column())
            }
            code if *code == SqlState::EXCLUSION_VIOLATION => {
                Self::refused(Constraint::Overlap, constraint)
            }
            code => match code.code() {
                "WC001" => Self::NoCause,
                "WC002" => Self::WrongCause,
                "WC003" => Self::NotAllowed,
                other => Self::Unexpected {
                    code: other.to_owned(),
                },
            },
        }
    }
}
