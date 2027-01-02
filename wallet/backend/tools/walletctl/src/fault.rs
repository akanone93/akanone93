// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why a procedure stopped. No text of a database, a key or a person is in it.

use kit_db::DbError;
use kit_program::config::ConfigFault;

/// Why a procedure stopped.
#[derive(Debug, thiserror::Error)]
pub enum Fault {
    /// The words of the call.
    #[error(
        "use: walletctl cell create|migrate|prepare|compare|numbers|restore|replay <file> \
         | walletctl part replace|rollback <file> | walletctl ledger prove <file>"
    )]
    Usage,
    /// The file of the call.
    #[error("the file is refused: {0}")]
    Plan(#[from] ConfigFault),
    /// The database is on another machine; administrators have no way into one.
    #[error("the database must be on this machine")]
    Elsewhere,
    /// The release is refused, before anything was changed.
    #[error("the release is refused: {0}")]
    Release(String),
    /// The server of the database, or a database with this name that is not of a cell.
    #[error("the database server: {0}")]
    Server(&'static str),
    /// A migration or a query.
    #[error("the database: {0}")]
    Database(#[from] DbError),
    /// The code belongs to a finished cell.
    #[error("WLT-1567: this code belongs to a cell that exists")]
    Exists,
    /// A file with a key cannot be written or read.
    #[error("the keys: {0}")]
    Keys(&'static str),
    /// A statement of a bank, or the list of its accounts.
    #[error("the statements: {0}")]
    Statements(&'static str),
    /// A restore that could not be carried out. The cell stays closed.
    #[error("not proven: {0}")]
    Restore(&'static str),
    /// A program of a part that could not be replaced.
    #[error("not done: {0}")]
    Part(&'static str),
    /// The proof was carried out and found differences. The signed result is the text.
    #[error("the procedure found differences")]
    Differences(String),
    /// The proof could not be carried out.
    #[error("the proof did not end: {0}")]
    Proof(&'static str),
}
