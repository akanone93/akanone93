// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `wallet-connector`: the module `connectors` behind the usual door.
//!
//! It holds the connectors of its signed release file and reaches the program of each over
//! `connector.v1`. No owner of calls reaches it yet.

mod bytes;
mod chosen;
mod ports;
mod release;
mod remote;
mod setup;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Connector>()
}
