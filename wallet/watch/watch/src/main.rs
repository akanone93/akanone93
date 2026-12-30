// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-watch <settings file>`: the watch of one cell. It serves its stop orders to the parts
//! of the cell and takes their confirmations. The network, the sessions of operators, the second
//! place, the proof key and the staff keys have no source in this build: each is refused by
//! name, and none keeps the program from serving.

mod server;
mod setup;

#[tokio::main]
async fn main() -> std::process::ExitCode {
    match setup::start().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(fault) => {
            setup::say(&format!("the watch does not start: {fault}"));
            std::process::ExitCode::FAILURE
        }
    }
}
