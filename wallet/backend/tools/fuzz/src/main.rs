// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `fuzz <seconds> <seed> [target…]`: plays changed inputs against each reader for this long.
//! An input that fails is kept in `found/<target>/` and ends the program with 1.

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use fuzz::{Limits, Report, Target, run, targets};

/// Prints what came of a run and keeps the input that failed; whether none did.
fn tell(target: Target, seed: u64, report: Report) -> std::io::Result<bool> {
    let mut out = std::io::stdout();
    let (name, inputs) = (target.name, report.inputs);
    let outcomes = report.outcomes;
    writeln!(
        out,
        "{name}: {inputs} inputs, {outcomes} outcomes, seed {seed}"
    )?;
    let Some((input, why)) = report.failed else {
        return Ok(true);
    };
    let found = Path::new(env!("CARGO_MANIFEST_DIR")).join("found");
    let folder = found.join(name);
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{seed}-{inputs}.bin"));
    std::fs::write(&file, input)?;
    writeln!(out, "  FAILED: {why}: {}", file.display())?;
    Ok(false)
}

fn work() -> Result<bool, String> {
    let mut words = std::env::args().skip(1);
    let mut number = |what: &str| {
        let word = words.next().and_then(|word| word.parse::<u64>().ok());
        word.ok_or_else(|| format!("no {what}: fuzz <seconds> <seed> [target...]"))
    };
    let (seconds, seed) = (number("seconds")?, number("seed")?);
    let named: Vec<String> = words.collect();
    let limits = Limits {
        time: Duration::from_secs(seconds),
        inputs: u64::MAX,
        one: Duration::from_secs(10),
        memory: 1 << 30,
    };
    let named: Vec<Target> = targets()
        .into_iter()
        .filter(|target| named.is_empty() || named.iter().any(|name| name == target.name))
        .collect();
    let at_once = std::thread::available_parallelism().map_or(1, usize::from);
    let mut sound = true;
    for some in named.chunks(at_once) {
        let runs = some.iter().map(|target| {
            let target = *target;
            let running = std::thread::spawn(move || run(target, seed, limits));
            (target, running)
        });
        for (target, running) in runs.collect::<Vec<_>>() {
            let report = running.join().map_err(|_| "a run ended by itself")?;
            sound &= tell(target, seed, report).map_err(|e| e.to_string())?;
        }
    }
    Ok(sound)
}

fn main() -> ExitCode {
    match work() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "{why}");
            ExitCode::from(2)
        }
    }
}
