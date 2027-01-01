// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `callback` of the edge: messages that external systems send by themselves
//! ([connectors](../../../../docs/modules/connectors.md) §4.5, steps 1 to 3). It checks address
//! and size, has the original kept for the watch, seals the message for the program that can
//! prove its sender, and hands it to the part `connector`. It understands nothing of a message
//! and holds no key that opens one (`CNX-040`).

mod paths;
mod setup;
mod take;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_wire::run::main::<setup::Callback>()
}
