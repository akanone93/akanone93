// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `testdata --seed <n> --profile <name> [--time <seconds>]` writes the data to the output,
//! and seed and simulated time to the error output. `--papers <folder>` writes a drawn document
//! for each person instead, `--markers <file>` the values to plant, and `--search <folder>` looks
//! for them; it fails when one is found, and names its kind and place only.

use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use testdata::{Profile, Run};

const USAGE: &str = "usage: testdata --seed <n> --profile RD-0|RD-1 [--time <seconds>]
       testdata --seed <n> --papers <folder> | --markers <file> | --search <folder>";

/// The documents of the first 200 persons.
fn papers(seed: u64, folder: &Path) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for index in 0..200 {
        std::fs::write(
            folder.join(format!("{index:03}.svg")),
            testdata::paper(seed, index),
        )?;
    }
    Ok(())
}

/// The values to plant, one on each line.
fn plant(seed: u64, file: &Path) -> io::Result<()> {
    let lines = testdata::markers(seed).into_iter();
    let lines = lines.map(|one| format!("{}\t{}\n", one.kind, one.value));
    std::fs::write(file, lines.collect::<String>())
}

/// Whether nothing was found.
fn clean(seed: u64, folder: &Path) -> io::Result<bool> {
    let hits = testdata::search(&testdata::markers(seed), folder)?;
    for (path, kinds) in &hits {
        writeln!(io::stderr(), "{}: {}", path.display(), kinds.join(", "))?;
    }
    Ok(hits.is_empty())
}

/// The other commands; nothing where the arguments are not one of them.
fn other(args: &[String]) -> Option<io::Result<bool>> {
    let [seed, value, command, path] = args else {
        return None;
    };
    let seed = value.parse().ok().filter(|_| seed == "--seed")?;
    let path = Path::new(path);
    match command.as_str() {
        "--papers" => Some(papers(seed, path).map(|()| true)),
        "--markers" => Some(plant(seed, path).map(|()| true)),
        "--search" => Some(clean(seed, path)),
        _ => None,
    }
}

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
    if let Some(done) = other(&args) {
        return match done {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::from(1),
            Err(_) => ExitCode::from(3),
        };
    }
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
