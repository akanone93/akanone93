// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Recovery after a break-in. Nothing of the old cell is believed: what is built again comes
//! from the archive, the books of the watch and outside systems, each with its own check.

pub mod books;
pub mod changes;
pub mod compare;
pub mod continuity;
mod evidence;
pub mod exits;
mod judge;
mod losses;
mod model;
pub mod plan;
pub mod ports;
pub mod replay;
pub mod witnessed;

/// The migrations of the state database of one rebuild.
pub const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_state.sql"),
    include_str!("../migrations/0002_opening.sql"),
    include_str!("../migrations/0003_losses.sql"),
];

/// Why something is not done. No variant holds content, so it can stand in a log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The archive does not fit.
    Archive(wallet_verify::Fault),
    /// A database did not answer, or refused. Nothing is known.
    Database,
    /// Something does not have the form.
    Form,
    /// An engine, a key or an outside system did not answer. Nothing is known.
    Port,
    /// Another run holds the rebuild.
    Busy,
    /// This is not what was begun: another cell, older data, or other content under one ID.
    Differs,
    /// What has to be true before is not: the step stays closed.
    Closed,
}

impl core::fmt::Display for Fault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self, f)
    }
}

impl core::error::Error for Fault {}

impl From<wallet_verify::Fault> for Fault {
    fn from(fault: wallet_verify::Fault) -> Self {
        Self::Archive(fault)
    }
}

/// A failure of a database, without its text, which could hold values.
fn db(_: tokio_postgres::Error) -> Fault {
    Fault::Database
}
