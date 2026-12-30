// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Prefixes and packages from the module map, and the scenarios of the tests.

use super::table::{Table, ticked};
use super::{DOCS, Documents};

pub(super) fn collect(_path: &str, table: &Table, docs: &mut Documents) {
    let column = |name: &str| table.header.iter().position(|h| h.starts_with(name));
    let Some(prefix_at) = column("Prefix") else {
        return;
    };
    let file_at = column("Module").or_else(|| column("File"));
    for (_, cells) in &table.rows {
        let Some(prefix) = cells.get(prefix_at).and_then(|c| ticked(c).next()) else {
            continue;
        };
        let files = docs.prefixes.entry(prefix.to_owned()).or_default();
        if let Some(cell) = file_at.and_then(|i| cells.get(i)) {
            for link in cell.split("](").skip(1) {
                if let Some((target, _)) = link.split_once(')') {
                    files.insert(format!("{DOCS}{target}"));
                }
            }
        }
        if let Some(package) = column("Package")
            .and_then(|i| cells.get(i))
            .and_then(|c| ticked(c).next())
        {
            docs.packages.insert(package.to_owned());
        }
    }
}
