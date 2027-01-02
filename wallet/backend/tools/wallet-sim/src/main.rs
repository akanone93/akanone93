// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-sim data --seed <n> --profile <name>` (testing §4.1): all test data, made by
//! program. The same version, seed and profile give the same bytes.

use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

use testdata::Profile;

const USAGE: &str = "usage: wallet-sim data --seed <n> --profile RD-0|RD-1";

fn arguments(args: &[String]) -> Option<(u64, Profile)> {
    let [command, seed, value, profile, name] = args else {
        return None;
    };
    let named = command == "data" && seed == "--seed" && profile == "--profile";
    Some((value.parse().ok().filter(|_| named)?, Profile::parse(name)?))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((seed, profile)) = arguments(&args) else {
        let _lost = writeln!(io::stderr(), "{USAGE}");
        return ExitCode::from(2);
    };
    let mut out = BufWriter::new(io::stdout().lock());
    match testdata::write(&mut out, seed, profile).and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(3),
    }
}
