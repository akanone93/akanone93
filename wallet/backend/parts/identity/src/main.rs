// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of the module `identity`. It serves the module and makes the signed lists of
//! sessions, persons and keys from which every part refuses (`IDN-054`). It asks the PIN
//! service, the guard and `parties` over the network; where the other side of a port does not
//! exist yet, the port refuses.

mod absent;
mod releases;
mod remote;
mod setup;
mod sim;
mod sms;
#[cfg(test)]
mod token_tests;
mod tokens;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<setup::Identity>()
}
