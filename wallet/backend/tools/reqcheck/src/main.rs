// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The command line of `reqcheck`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let start = std::env::current_dir().unwrap_or_default();
    let mut out = std::io::stdout().lock();
    let run = std::panic::catch_unwind(move || match args.split_first() {
        Some((command, rest)) if command == "plan" => reqcheck::plan::run(rest, &start, &mut out),
        _ => reqcheck::cli::run(&args, &start, &mut out),
    });
    ExitCode::from(run.unwrap_or(3))
}
