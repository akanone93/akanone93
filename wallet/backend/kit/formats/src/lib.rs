// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The formats of banks, networks and card hosts as facts, and facts as their messages: ISO 20022
//! (`pain.001`, `pain.002`, `pacs.002`, `pacs.004`, `pacs.008`, `camt.053`), MT940 and ISO 8583.
//!
//! Everything that is read here may be made by an attacker (connector contract §8.4). The
//! functions are pure; each has its bounds in front of its work; a number is read as text and
//! never as floating point; what is not understood is refused and never guessed.

mod card;
mod incoming;
mod mt940;
mod statement;
mod status;
mod transfer;
mod units;
mod xml;

pub use card::{CardFault, CardMessage, Fields, Kind, Layout, PLAIN};
pub use incoming::{Incoming, returned, settled};
pub use mt940::mt940;
pub use statement::{Entry, Side, Statement, camt053};
pub use status::{State, Status, statuses};
pub use transfer::{Form, Party, Transfer, enquire, is_iban, write, write_file};

/// Why foreign bytes give no facts. It says nothing of their content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatFault {
    /// Longer, deeper or more than the contract allows.
    TooLarge,
    /// Not of this format, or with something that the reader refuses.
    Unreadable,
    /// Read, and its own sums or numbers contradict each other.
    Contradiction,
}

/// The longest message that is read.
pub const MESSAGE_BYTES: usize = 4 << 20;
/// The longest file that is read at once.
pub const FILE_BYTES: usize = 64 << 20;
