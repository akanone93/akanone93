// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of the part `people`: `parties` and `consent`, each with its own sign-in at
//! the database and its own address. Where the other side of a port does not exist yet, the
//! port refuses.

mod absent;
mod ages;
mod chosen;
mod keys;
mod news;
mod setup;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::People>()
}
