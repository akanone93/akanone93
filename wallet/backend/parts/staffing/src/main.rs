// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of the module `staff`. It serves the module and makes the signed lists of the
//! keys and ended sessions of staff (`IDN-054`). Where the other side of a port does not exist
//! yet, the port refuses: nobody signs in through this program yet.

mod setup;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Access>()
}
