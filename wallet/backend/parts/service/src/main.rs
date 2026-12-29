// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of the modules of the part `service` and of the modules of `staff` that serve
//! the same way: one process for each module, the module by its configuration, with its own
//! sign-in at the database. Where the other side of a port does not exist yet, the port
//! refuses.

mod absent;
mod around;
mod asked;
mod chosen;
mod joined;
mod messaging;
mod net;
mod operating;
mod payments;
mod reports;
mod setup;
mod transfers;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Service>()
}
