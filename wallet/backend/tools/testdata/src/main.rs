// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `testdata --seed <n> --profile <name> [--time <seconds>]` writes the data to the output,
//! and seed and simulated time to the error output.

use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

use testdata::{Profile, Run};

const USAGE: &str = "usage: testdata --seed <n> --profile RD-0|RD-1 [--time <seconds>]";

fn arguments(args: &[String]) -> Option<(Run, Profile)> {
    let (mut seed, mut time, mut profile) = (None, None, None);
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        let value = args.next()?.as_str();
        let slot = match flag.as_str() {
            "--seed" => &mut seed,
            "--time" => &mut time,
            "--profile" => &mut profile,
            _ => return None,
        };
        if slot.replace(value).is_some() {
            return None;
        }
    }
    seed?;
    Some((Run::read(seed, time).ok()?, Profile::parse(profile?)?))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((run, profile)) = arguments(&args) else {
        let _lost = writeln!(io::stderr(), "{USAGE}");
        return ExitCode::from(2);
    };
    let mut out = BufWriter::new(io::stdout().lock());
    let written = writeln!(io::stderr(), "{}", run.line())
        .and_then(|()| testdata::write(&mut out, run.seed, profile))
        .and_then(|()| out.flush());
    if written.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(3)
    }
}
