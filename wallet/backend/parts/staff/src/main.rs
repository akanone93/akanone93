// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of the part `staff` for the module configuration: one process, one module, its
//! own sign-in at the database. Started with the path of its configuration file.
//!
//! All operations of the module are served to the parts that the table names. The calls of
//! staff persons need the signed lists of the module `staff`, which do not exist yet: they are
//! refused.

mod setup;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Staff>()
}
