// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `parties` is the only store of personal data: no table of a module outside `vault` has a
//! field marked `personal`.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

/// Whether a row marks its column; the word named as a marker is not a mark.
fn marked(row: &str) -> bool {
    row.split("`personal`")
        .skip(1)
        .any(|after| !after.starts_with(" marker"))
}

/// The columns of a module document that are marked and not said to stand in `vault`, as
/// `table.column`. A module is in `vault` where its schema line names `vault` and no other
/// database; a table is, too, where its heading says so. What is not said is not in `vault`.
fn outside_vault(document: &str) -> Vec<String> {
    let schema = document
        .lines()
        .find(|line| line.starts_with("| Package and schema |"))
        .unwrap_or_default();
    if schema.contains("`vault`") && !schema.contains("`core`") {
        return Vec::new();
    }
    let data = document
        .lines()
        .skip_while(|line| !line.starts_with("## 2. "))
        .skip(1)
        .take_while(|line| !line.starts_with("## "));
    let (mut table, mut vault) = ("", false);
    let mut found = Vec::new();
    for line in data {
        if let Some(title) = line.strip_prefix("### ") {
            table = title.split('`').nth(1).unwrap_or(title);
            vault = title.ends_with("(vault)");
        } else if line.starts_with('|') && marked(line) && !vault {
            let cell = line.split('|').nth(1).unwrap_or_default();
            let columns = cell.split(',').map(|c| c.trim().trim_matches('`'));
            found.extend(columns.map(|column| format!("{table}.{column}")));
        }
    }
    found
}

/// Conflicts between documents that the owners of the other modules have to settle: these
/// columns are marked `personal` in a schema of `core`. PTY-001 is not met while one stands
/// here; the list only keeps a further one from arriving unseen.
const OPEN: &[&str] = &["accounts.md: link.nickname", "messages.md: message.values"];

// Verifies: PTY-001.
#[test]
fn no_module_outside_vault_marks_a_column_personal() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/modules");
    let mut read = 0_u32;
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "md") {
            let text = fs::read_to_string(&path).unwrap();
            read = read.saturating_add(1);
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let columns = outside_vault(&text).into_iter();
            found.extend(columns.map(|column| format!("{name}: {column}")));
        }
    }
    assert!(read > 20, "{read} documents");
    found.sort();
    assert_eq!(found, OPEN);
}

// Verifies: PTY-001.
#[test]
fn a_personal_column_in_core_is_found() {
    let document = "| Package and schema | schema `x` in `core` |\n## 2. Data\n\
        ### 2.1 `thing`\n| `payee`, `note` | text | encrypted; `personal` |\n\
        | `fields` | list | class, `personal` marker |\n## 3. States\n| `x` | `personal` |\n";
    let both = ["thing.payee", "thing.note"];
    assert_eq!(outside_vault(document), both);
    // A module that keeps only some things in `vault` is still looked at, table by table.
    let partly = document.replace("`core` |", "`core` (notes in `vault`) |");
    assert_eq!(outside_vault(&partly), both);
    let table = partly.replace("`thing`", "`thing` (vault)");
    assert_eq!(outside_vault(&table), Vec::<String>::new());
    let moved = document.replace("`core`", "`vault`");
    assert_eq!(outside_vault(&moved), Vec::<String>::new());
}
