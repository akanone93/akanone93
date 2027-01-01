// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program around a connector: it serves `connector.v1` to the part `connector` alone, hands
//! each finished message to its own gate, and knows no other address. It holds no credential and
//! no database, and nothing of it is needed after a restart (connectors.md §4.1). A connector
//! adds its [`Partner`]: what it offers, and the pure functions of its operations.

mod gate;
mod run;
mod serve;
pub mod server;
mod setup;

use std::process::ExitCode;

pub use kit_connector::Manifest;
pub use run::Run;
use serde_json::Value;

/// One connector.
pub trait Partner: Send + Sync + 'static {
    /// What it offers.
    const MANIFEST: Manifest;
    /// Runs one of its operations with [`Run::operation`]; nothing for another name.
    fn run(operation: &str, run: Run<'_>) -> Option<Value>;
}

/// The whole of `main` of a connector.
pub fn main<P: Partner>() -> ExitCode {
    kit_wire::run::main::<setup::Around<P>>()
}
