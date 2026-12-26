// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `connector-sample`: a SIMULATOR of a connector program and of the external
//! system behind it, with the scenarios of `wallet-sim`. It has no database and no credential
//! of anything, sends nothing anywhere, and writes what it would send as an SMS into its
//! outbox. It serves `connector.v1` to the part `connector` alone and never runs in `live`.

mod serve;
mod server;
mod setup;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Sample>()
}
