// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `wallet-engine`: ledger, wallets, pricing-limits and movement in one process and
//! one database transaction (architecture.md §4). Started with the path of its configuration
//! file.

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_program::run::main::<engine_part::Program>()
}
