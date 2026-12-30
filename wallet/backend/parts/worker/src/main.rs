// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `worker`: it gives up everything, does one thing with its input, writes the
//! answer and ends. Without an argument or with `csv` it reads a file of foreign origin and says
//! in one line what it is. With `paper` or `picture` and the folder of the fonts it draws a paper.

use std::ffi::OsString;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::ExitCode;

use kit_sandbox::{Bounds, Rules, give_up};

fn alone(bounds: Bounds) -> Option<()> {
    let rules = Rules {
        bounds: Some(bounds),
        ..Rules::default()
    };
    give_up(&rules).ok()
}

fn input(most: usize) -> Option<Vec<u8>> {
    let most = u64::try_from(most).ok()?.checked_add(1)?;
    let mut bytes = Vec::new();
    let mut from = std::io::stdin().lock().take(most);
    from.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn paper(folder: &OsString, as_picture: bool) -> Option<Vec<u8>> {
    // The last look at the file system.
    let fonts = worker::Fonts::read(Path::new(folder))?;
    alone(worker::DRAWING)?;
    let drawn = worker::drawn(&input(kit_document::MOST_INPUT)?, fonts)?;
    if as_picture {
        worker::pictured(drawn)
    } else {
        Some(drawn)
    }
}

fn run() -> Option<()> {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let first = arguments.first().and_then(|a| a.to_str());
    let answer = match (first, arguments.get(1)) {
        (Some("paper"), Some(fonts)) => paper(fonts, false)?,
        (Some("picture"), Some(fonts)) => paper(fonts, true)?,
        (Some("paper" | "picture"), None) => return None,
        _ => {
            alone(worker::BOUNDS)?;
            let bytes = input(worker::MOST_INPUT)?;
            worker::inspect(&bytes, first == Some("csv"))
                .line()
                .into_bytes()
        }
    };
    std::io::stdout().lock().write_all(&answer).ok()
}

fn main() -> ExitCode {
    match run() {
        Some(()) => ExitCode::SUCCESS,
        None => ExitCode::FAILURE,
    }
}
