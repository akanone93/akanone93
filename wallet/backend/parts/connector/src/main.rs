// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `wallet-connector`: the module `connectors` behind the usual door.
//!
//! It holds at most one connector, that of its signed release file, and reaches its program
//! over `connector.v1`. No owner of calls reaches it yet.

mod bytes;
mod ports;
mod release;
mod remote;
mod setup;
mod signed;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Connector>()
}
