// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `api` of the edge: sealed calls of the app, through the gateway of the platform
//! and through the second address ([platform](../../../../docs/platform-integration.md) §4).
//! The library decides about a call; this program gives it its entrances, its keys, the copy of
//! what has ended, and the way to the part that acts.

mod program;

use std::process::ExitCode;

fn main() -> ExitCode {
    kit_wire::run::main::<program::setup::ApiProgram>()
}
