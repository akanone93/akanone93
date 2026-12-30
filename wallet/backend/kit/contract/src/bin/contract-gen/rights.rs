// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rights of persons who act for a company, a shop or a partner. Their tables stand in two
//! documents and name the operations of all modules, so they are read as one (`BUS-019`,
//! `MER-016`).

use std::collections::BTreeSet;

use crate::document::{Document, Grant};
use crate::tables::{rows, terms, without_links};

const RIGHTS: [&str; 3] = ["Right", "Allows", "Operations"];

/// The full names of a cell: a name without a package belongs to the package before it.
fn full(package: &str, cell: &str) -> Result<Vec<String>, String> {
    let mut package = package.to_owned();
    let mut found = Vec::new();
    for term in terms(cell) {
        let name = match term.split_once('.') {
            Some((of, name)) => {
                of.clone_into(&mut package);
                name.to_owned()
            }
            None => term,
        };
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(format!("{name:?} is no operation"));
        }
        found.push(format!("{package}.{name}"));
    }
    Ok(found)
}

/// Every right of one document with all that it opens. An operation that no module has is
/// refused, since a mistyped name would otherwise close one without a word.
pub(crate) fn read(
    package: &str,
    file: &str,
    text: &str,
    known: &BTreeSet<&str>,
) -> Result<Vec<Grant>, String> {
    let mut found = Vec::new();
    for row in rows(file, text, &RIGHTS)? {
        let at = |fault: String| format!("{file}:{}: {fault}", row.line);
        let operations = full(package, row.cell(2)).map_err(at)?;
        if let Some(name) = operations
            .iter()
            .find(|name| !known.contains(name.as_str()))
        {
            return Err(at(format!("no module has the operation {name}")));
        }
        found.extend(terms(row.cell(0)).into_iter().map(|name| Grant {
            name,
            allows: without_links(row.cell(1)),
            operations: operations.clone(),
            text: without_links(row.cell(2)),
        }));
    }
    Ok(found)
}

/// Gives a document the rights of all tables that open one of its operations. Its own rights
/// stay as they are, also those that open only what others hold.
pub(crate) fn add(document: &mut Document, all: &[Grant]) {
    let prefix = format!("{}.", document.package);
    for grant in all {
        let own = grant.operations.iter().filter(|o| o.starts_with(&prefix));
        let operations: Vec<String> = own.cloned().collect();
        let known = document.rights.iter_mut().find(|r| r.name == grant.name);
        match known {
            Some(right) => right.operations = operations,
            None if operations.is_empty() => {}
            None => document.rights.push(Grant {
                name: grant.name.clone(),
                allows: grant.allows.clone(),
                operations,
                text: grant.text.clone(),
            }),
        }
    }
}

#[cfg(test)]
#[path = "rights_tests.rs"]
mod tests;
