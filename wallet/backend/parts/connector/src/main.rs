// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `wallet-connector`: the module `connectors` behind the usual door.
//!
//! No registration, connector program, owner of calls or key of a release reaches it yet, so
//! it holds no connector and every call to an external system is refused.

mod ports;
mod setup;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Connector>()
}
