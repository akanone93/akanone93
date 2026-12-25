// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of the part `staff` for the module configuration: one process, one module, its
//! own sign-in at the database. Started with the path of its configuration file.
//!
//! The calls of staff persons need passes and the registers of the module `staff`, which do not
//! exist yet: they are refused. Served are the reading operations for other modules.

mod door;
mod setup;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Staff>()
}
