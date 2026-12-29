// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every part of a cell does towards the watch, whatever else it does: [`Spool`] keeps the
//! records until the watch has them (SAF-004), and [`Receiver`] obeys stop orders (PRF-010).

mod console;
mod orders;
mod spool;

pub use console::{Assertions, console_approved};
pub use orders::{Held, LiftKeys, LiftSigned, OrderError, Receiver, Served, Source, lift_content};
pub use spool::{RecordStore, Spool, SpoolError};
