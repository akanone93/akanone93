// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-gate check <file>`: reads a registration as the gate reads it and prints the digest
//! that two staff sign. The interface through which a gate serves is not built yet.

use std::io::Write as _;
use std::process::ExitCode;

use proofs::Word as _;

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let (command, file, more) = (arguments.next(), arguments.next(), arguments.next());
    let digest = match (command, file, more) {
        (Some(command), Some(file), None) if command == "check" => std::fs::read(file)
            .ok()
            .and_then(|bytes| wallet_gate::digest(&bytes)),
        _ => None,
    };
    let written = digest.map(|digest| writeln!(std::io::stdout(), "{}", digest.write()));
    match written {
        Some(Ok(())) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
