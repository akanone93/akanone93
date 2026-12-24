// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every part of a cell does towards the watch, whatever else it does: [`Spool`] keeps the
//! records until the watch has them (SAF-004).

mod spool;

pub use spool::{RecordStore, Spool, SpoolError};
