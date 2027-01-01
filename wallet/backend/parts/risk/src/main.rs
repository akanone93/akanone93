// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of the part `risk`. Where the other side of a port does not exist yet, the port
//! refuses.

mod asked;
mod bell;
mod chosen;
mod keys;
mod news;
mod setup;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::RiskProgram>()
}
