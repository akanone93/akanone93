// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Arguments, inputs and exit codes.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::checks;
use crate::docs::Documents;
use crate::evidence::Evidence;
use crate::report;
use crate::tree::Tree;

const USAGE: &str = "usage: reqcheck check [--results DIR] [--strict] | reqcheck report";

struct Options {
    report: bool,
    strict: bool,
    results: Option<PathBuf>,
}

fn options(args: &[String]) -> Option<Options> {
    let mut args = args.iter();
    let mut options = Options {
        report: match args.next()?.as_str() {
            "check" => false,
            "report" => true,
            _ => return None,
        },
        strict: false,
        results: None,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--strict" if !options.report => options.strict = true,
            "--results" if !options.report => options.results = Some(args.next()?.into()),
            _ => return None,
        }
    }
    Some(options)
}

/// Runs one command from the folder `start` and returns the exit code.
///
/// 0 means no finding, 1 at least one, 2 wrong use or an input that cannot be read.
pub fn run(args: &[String], start: &Path, out: &mut dyn Write) -> u8 {
    let Some(options) = options(args) else {
        return if writeln!(out, "{USAGE}").is_ok() {
            2
        } else {
            3
        };
    };
    match judge(&options, start, out) {
        Ok(code) => code,
        Err(error) => {
            if writeln!(out, "cannot read: {error}").is_ok() {
                2
            } else {
                3
            }
        }
    }
}

fn judge(options: &Options, start: &Path, out: &mut dyn Write) -> io::Result<u8> {
    let root = start
        .ancestors()
        .find(|p| p.join("wallet/docs").is_dir())
        .ok_or_else(|| io::Error::other("no folder wallet/docs above the current one"))?;
    let tree = Tree::load(root)?;
    let docs = Documents::read(&tree);
    let commit = commit(root);
    let folder = match (&options.results, &commit) {
        (Some(folder), _) => Some(start.join(folder)),
        (None, Some(commit)) => Some(root.join("wallet/test/results").join(commit)),
        (None, None) => None,
    };
    let results = results(folder.as_deref(), options.results.is_some())?;
    let evidence =
        Evidence::read(&tree, &results, commit.as_deref()).map_err(|e| io::Error::other(e.0))?;
    if options.report {
        report::summary(out, &docs)?;
        return Ok(0);
    }
    let found = checks::run(&tree, &docs, &evidence, options.strict);
    report::findings(out, &found)?;
    if let Some(folder) = folder.filter(|f| f.is_dir()) {
        std::fs::write(folder.join("reqcheck.json"), report::json(&found))?;
        std::fs::write(
            folder.join("requirements.csv"),
            report::matrix(&docs, &evidence),
        )?;
    }
    Ok(u8::from(!found.is_empty()))
}

/// The commit of a clean working tree; none otherwise, so that no result counts.
fn commit(root: &Path) -> Option<String> {
    #[expect(
        clippy::disallowed_types,
        reason = "a tool of the repository asks git; it is no part of a cell"
    )]
    let git = |args: &[&str]| {
        let run = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output();
        let run = run.ok().filter(|o| o.status.success())?;
        String::from_utf8(run.stdout).ok()
    };
    let dirty = git(&["status", "--porcelain"])?;
    let head = git(&["rev-parse", "HEAD"])?.trim().to_owned();
    dirty.trim().is_empty().then_some(head)
}

/// The XML files of a folder; a folder that was named must exist.
fn results(folder: Option<&Path>, named: bool) -> io::Result<Vec<(String, String)>> {
    let Some(folder) = folder.filter(|f| named || f.is_dir()) else {
        return Ok(Vec::new());
    };
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "xml") {
            files.push((path.display().to_string(), std::fs::read_to_string(&path)?));
        }
    }
    files.sort();
    Ok(files)
}
