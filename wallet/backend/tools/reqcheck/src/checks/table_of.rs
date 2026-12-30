// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tables and code marks of one document, shared by the comparisons.

use crate::docs::DOCS;
use crate::docs::table::{Table, tables, ticked};
use crate::tree::{Tree, has_extension};

/// A table with the file it stands in.
pub(super) struct Placed {
    pub(super) file: String,
    pub(super) table: Table,
}

/// Every table of the documents whose path starts with `wallet/docs/` and `under`.
pub(super) fn all(tree: &Tree, under: &str) -> Vec<Placed> {
    let start = format!("{DOCS}{under}");
    tree.files
        .iter()
        .filter(|(p, _)| p.starts_with(&start) && has_extension(p, "md"))
        .flat_map(|(path, text)| {
            tables(text).into_iter().map(move |table| Placed {
                file: path.clone(),
                table,
            })
        })
        .collect()
}

/// The names in code marks.
pub(super) fn marks(cell: &str) -> Vec<String> {
    ticked(cell).map(str::to_owned).collect()
}

/// Operations of a cell; after the first one the package is left out.
pub(super) fn operations(cell: &str) -> Vec<String> {
    let mut package = String::new();
    let mut found = Vec::new();
    for name in ticked(cell) {
        if let Some((head, _)) = name.split_once('.') {
            head.clone_into(&mut package);
            found.push(name.to_owned());
        } else if !package.is_empty() {
            found.push(format!("{package}.{name}"));
        }
    }
    found
}

/// The cell at a place, empty if the row is short.
pub(super) fn at(cells: &[String], place: usize) -> &str {
    cells.get(place).map_or("", String::as_str)
}
