// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register of calls (`registers/calls/<module>.tsv`, proofs §2.4): which changing
//! operations of other modules an operation leads to. It is written by hand, each line for a
//! call that the code makes below a pass; here it is checked and written as the table that
//! `belongs` reads.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::map::Map;

/// What the interfaces tell about one operation.
pub(crate) struct Known {
    /// The module that holds it.
    pub(crate) module: String,
    pub(crate) changes: bool,
    /// Whether a person calls it, so that a pass of it exists.
    pub(crate) by_person: bool,
    /// The passes that it takes, where its document names them.
    pub(crate) named_passes: Vec<String>,
}

/// Every operation by its full name.
pub(crate) type Operations = BTreeMap<String, Known>;
/// The called operations of each operation.
pub(crate) type Table = BTreeMap<String, BTreeSet<String>>;

/// Whether the module map lets one module call another. Reports are built on the work of
/// operations and not the reverse, so that way of the cycle does not exist.
fn may_call(map: &Map, from: &str, to: &str) -> bool {
    let back = from == "operations" && to == "reporting";
    let calls = map.module(from).map(|module| map.may_call(module));
    !back && calls.is_some_and(|calls| calls.iter().any(|name| name == to))
}

/// The first called operation that no chain of calls reaches from this module.
fn unreached<'a>(
    module: &str,
    called: &'a BTreeSet<String>,
    operations: &Operations,
    map: &Map,
) -> Option<&'a String> {
    let mut reached = BTreeSet::from([module]);
    let mut left: Vec<(&String, &str)> = called
        .iter()
        .filter_map(|name| Some((name, operations.get(name)?.module.as_str())))
        .collect();
    loop {
        let before = left.len();
        left.retain(|(_, to)| {
            let found = reached.iter().any(|from| may_call(map, from, to));
            if found {
                reached.insert(to);
            }
            !found
        });
        if left.len() == before {
            return left.first().map(|(name, _)| *name);
        }
    }
}

fn line_fault(module: &str, line: &str, operations: &Operations) -> Result<(), &'static str> {
    let Some((operation, called)) = line.split_once('\t') else {
        return Err("is not two names with a tab between them");
    };
    let (Some(of), Some(to)) = (operations.get(operation), operations.get(called)) else {
        return Err("names an unknown operation");
    };
    if of.module != module {
        return Err("names an operation of another module first");
    }
    if to.module == module {
        return Err("names no operation of another module");
    }
    if !of.changes || !to.changes {
        return Err("names an operation that changes nothing");
    }
    if !of.by_person {
        return Err("starts at an operation that no person calls");
    }
    if !to.named_passes.is_empty() {
        return Err("names an operation whose document names its passes");
    }
    Ok(())
}

/// Reads and checks the register of one module.
///
/// The error names the first line that is refused.
pub(crate) fn read(
    module: &str,
    text: &str,
    operations: &Operations,
    map: &Map,
) -> Result<Table, String> {
    let file = format!("registers/calls/{module}.tsv");
    let mut table = Table::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fault = |why: &str| format!("{file}: `{line}` {why}");
        line_fault(module, line, operations).map_err(fault)?;
        let (operation, called) = line.split_once('\t').unwrap_or_default();
        let new = table.entry(operation.to_owned()).or_default();
        if !new.insert(called.to_owned()) {
            return Err(fault("stands twice"));
        }
    }
    for (operation, called) in &table {
        if let Some(name) = unreached(module, called, operations, map) {
            return Err(format!(
                "{file}: `{operation}\t{name}`: the module map does not let call"
            ));
        }
    }
    Ok(table)
}

/// The operations whose documents name the passes that they take. The caller has no declaration
/// of them (`ARC-001`), so the table tells it when a pass may be handed on.
fn named(operations: &Operations) -> Table {
    let taking = operations
        .iter()
        .filter(|(_, one)| !one.named_passes.is_empty());
    taking
        .map(|(name, one)| (name.clone(), one.named_passes.iter().cloned().collect()))
        .collect()
}

fn rows(out: &mut String, table: &Table) -> std::fmt::Result {
    for (name, all) in table {
        writeln!(out, "    ({name:?}, &[")?;
        for one in all {
            writeln!(out, "        {one:?},")?;
        }
        writeln!(out, "    ]),")?;
    }
    writeln!(out, "];")
}

/// The tables as `kit-contract` holds them.
pub(crate) fn render(table: &Table, operations: &Operations) -> Result<String, std::fmt::Error> {
    let mut out = String::from(
        "// SPDX-FileCopyrightText: 2026 Plux contributors\n\
         // SPDX-License-Identifier: LicenseRef-Wallet-Proprietary\n\n\
         // Generated by contract-gen from registers/calls. Do not edit.\n\n\
         //! The register of calls.\n\n",
    );
    writeln!(
        out,
        "/// Which changing operations of other modules an operation leads to (proofs §2.4):\n\
         /// the operation and those that it leads to, both sorted.\n\
         #[rustfmt::skip]\n\
         pub const CALLS: &[(&str, &[&str])] = &["
    )?;
    rows(&mut out, table)?;
    writeln!(
        out,
        "\n/// The operations whose documents name the passes that they take, and those passes,\n\
         /// both sorted.\n\
         #[rustfmt::skip]\n\
         pub const NAMED_PASSES: &[(&str, &[&str])] = &["
    )?;
    rows(&mut out, &named(operations))?;
    Ok(out)
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
