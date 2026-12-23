// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes the register of errors from the error tables of the documents.
//!
//! `errors-gen <wallet folder>` writes the files; with `--check` it only compares them.

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

#[path = "errors-gen/client.rs"]
mod client;
#[path = "errors-gen/lists.rs"]
mod lists;
#[path = "errors-gen/output.rs"]
mod output;
#[path = "errors-gen/render.rs"]
mod render;
#[path = "errors-gen/source.rs"]
mod source;

fn run(arguments: &[String]) -> Result<String, String> {
    let (root, check) = match arguments {
        [root] => (root, false),
        [root, flag] if flag == "--check" => (root, true),
        _ => return Err("usage: errors-gen <wallet folder> [--check]".to_owned()),
    };
    let root = Path::new(root);
    let register = source::read(root)?;
    let files = render::files(&register)?;
    if check {
        output::check(root, &files)?;
    } else {
        output::write(root, &files)?;
    }
    let count: usize = register.iter().map(|module| module.errors.len()).sum();
    Ok(format!("{count} errors of {} modules", register.len()))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(summary) => {
            let _ignored = writeln!(std::io::stderr(), "errors-gen: {summary}");
            ExitCode::SUCCESS
        }
        Err(fault) => {
            let _ignored = writeln!(std::io::stderr(), "errors-gen: {fault}");
            ExitCode::FAILURE
        }
    }
}
