// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The command line tool of an installation. Started as `walletctl cell create <file>`,
//! `walletctl cell migrate <file>`, `walletctl cell prepare <file>`, `walletctl cell compare
//! <file>`, `walletctl cell numbers|restore|replay <file>`, `walletctl part replace|rollback
//! <file>` or `walletctl ledger prove <file>`.

use std::ffi::OsString;
use std::io::Write as _;
use std::process::ExitCode;

fn main() -> ExitCode {
    let words: Vec<OsString> = std::env::args_os().skip(1).collect();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let Ok(runtime) = runtime else {
        return ExitCode::FAILURE;
    };
    match runtime.block_on(Box::pin(walletctl::run(&words))) {
        Ok(text) => {
            let written = std::io::stdout().write_all(text.as_bytes());
            if written.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(walletctl::Fault::Differences(text)) => {
            drop(std::io::stdout().write_all(text.as_bytes()));
            ExitCode::from(2)
        }
        Err(fault) => {
            drop(writeln!(std::io::stderr(), "{fault}"));
            ExitCode::FAILURE
        }
    }
}
