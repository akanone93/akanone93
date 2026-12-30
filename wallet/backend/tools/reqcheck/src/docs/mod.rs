// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Strict reader of the documents under `wallet/docs/`.

mod map;
mod names;
mod rows;
pub mod table;

use crate::tree::has_extension;
use std::collections::{BTreeMap, BTreeSet};

use crate::checks::Finding;
use crate::tree::Tree;

pub use names::{Definition, Kind};
pub use rows::{Example, Row, is_example_id, is_id};

/// The folder of the documents.
pub const DOCS: &str = "wallet/docs/";

/// Everything that the checks need from the documents.
#[derive(Debug, Default)]
pub struct Documents {
    /// Requirement rows in the order of the files.
    pub rows: Vec<Row>,
    /// Acceptance examples.
    pub examples: Vec<Example>,
    /// Defined operations, events, errors, settings, permissions and rights.
    pub definitions: Vec<Definition>,
    /// Prefix to the files in which its rows stand, from the module map.
    pub prefixes: BTreeMap<String, BTreeSet<String>>,
    /// Package names of the module map.
    pub packages: BTreeSet<String>,
    /// Journeys, faults, load profiles and invariants with file and line.
    pub scenarios: Vec<(String, String, usize)>,
    /// Rows that could not be read.
    pub unreadable: Vec<Finding>,
}

impl Documents {
    /// Reads all documents of the tree; a row that cannot be read becomes a finding.
    #[must_use]
    pub fn read(tree: &Tree) -> Self {
        let mut docs = Self::default();
        for (path, text) in &tree.files {
            if !path.starts_with(DOCS) || !has_extension(path, "md") {
                continue;
            }
            for table in table::tables(text) {
                rows::collect(path, &table, &mut docs);
                names::collect(path, &table, &mut docs);
                if path.ends_with("/testing.md") {
                    scenarios(path, &table, &mut docs);
                }
                if path.ends_with("/module-map.md") || path.ends_with("/conventions.md") {
                    map::collect(path, &table, &mut docs);
                }
            }
        }
        docs
    }
}

/// Collects the journeys, faults, load profiles and invariants of the testing document.
fn scenarios(path: &str, table: &table::Table, docs: &mut Documents) {
    for (line, cells) in &table.rows {
        let Some(first) = cells.first().and_then(|c| c.split_whitespace().next()) else {
            continue;
        };
        if is_scenario(first) {
            docs.scenarios
                .push((first.to_owned(), path.to_owned(), *line));
        }
    }
}

/// Whether the text is the ID of a journey, fault, load profile or invariant.
#[must_use]
pub fn is_scenario(text: &str) -> bool {
    text.split_once('-').is_some_and(|(letter, number)| {
        matches!(letter, "J" | "F" | "L" | "N")
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
    })
}
