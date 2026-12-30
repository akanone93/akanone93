// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `worker`: it gives up everything, reads one file from its input, writes one
//! line and ends.

use std::io::{Read as _, Write as _};
use std::process::ExitCode;

use kit_sandbox::{Rules, give_up};

fn run() -> Option<()> {
    let table_wanted = std::env::args_os().nth(1).is_some_and(|a| a == "csv");
    let rules = Rules {
        bounds: Some(worker::BOUNDS),
        ..Rules::default()
    };
    give_up(&rules).ok()?;
    let most = u64::try_from(worker::MOST_INPUT).ok()?.checked_add(1)?;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(most)
        .read_to_end(&mut bytes)
        .ok()?;
    let line = worker::inspect(&bytes, table_wanted).line();
    std::io::stdout().lock().write_all(line.as_bytes()).ok()
}

fn main() -> ExitCode {
    match run() {
        Some(()) => ExitCode::SUCCESS,
        None => ExitCode::FAILURE,
    }
}
