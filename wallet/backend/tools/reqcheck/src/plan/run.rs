// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The command `reqcheck plan [--branch NAME]...` (`DLV-003`).

use std::io::{self, Write};
use std::path::Path;

use super::{read, report};
use crate::checks;
use crate::docs::Documents;
use crate::report::findings;
use crate::tree::Tree;

const USAGE: &str = "usage: reqcheck plan [--branch NAME]...";

/// Prints the state of every step from the folder `start`, then every number of the plan
/// that differs from the counted one.
///
/// 0 means all numbers agree, 1 that one differs, 2 wrong use or an input that cannot be
/// read, 3 a failed write. Each `--branch` names a branch that exists and claims its step.
pub fn run(args: &[String], start: &Path, out: &mut dyn Write) -> u8 {
    let mut branches = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--branch", Some(name)) => branches.push(name.clone()),
            _ => return writeln!(out, "{USAGE}").map_or(3, |()| 2),
        }
    }
    print(start, &branches, out)
        .unwrap_or_else(|error| writeln!(out, "cannot read: {error}").map_or(3, |()| 2))
}

fn print(start: &Path, branches: &[String], out: &mut dyn Write) -> io::Result<u8> {
    let root = start
        .ancestors()
        .find(|p| p.join("wallet/docs").is_dir())
        .ok_or_else(|| io::Error::other("no folder wallet/docs above the current one"))?;
    let tree = Tree::load(root)?;
    let plan = read(&tree);
    if plan.steps.is_empty() {
        return Err(io::Error::other("the plan has no step"));
    }
    report(out, &tree, &plan, branches)?;
    let found = checks::plan_numbers(&tree, &Documents::read(&tree), &plan);
    findings(out, &found)?;
    Ok(u8::from(!found.is_empty()))
}
