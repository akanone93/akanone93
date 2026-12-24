// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `parties` is the only store of personal data: no table of a module outside `vault` has a
//! field marked `personal`.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

/// The fields marked `personal` that a module document declares, unless its schema is in
/// `vault`.
fn outside_vault(document: &str) -> Vec<String> {
    let in_vault = document
        .lines()
        .any(|line| line.starts_with("| Package and schema") && line.contains("`vault`"));
    if in_vault {
        return Vec::new();
    }
    let data = document
        .lines()
        .skip_while(|line| !line.starts_with("## 2. "))
        .skip(1)
        .take_while(|line| !line.starts_with("## "));
    data.filter(|line| {
        let cells: Vec<_> = line.split('|').map(str::trim).collect();
        line.starts_with('|') && cells.iter().any(|cell| cell.starts_with("`personal`"))
    })
    .map(str::to_owned)
    .collect()
}

/// A conflict between two documents that the owner of the other module has to settle:
/// `message.message.values` is marked `personal` in a schema of `core`. PTY-001 is not met
/// while it stands here; the list only keeps a second one from arriving unseen.
const OPEN: &[&str] = &["messages.md: `values`"];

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
            found.extend(outside_vault(&text).into_iter().map(|row| {
                let field = row.split('|').nth(1).unwrap_or_default().trim().to_owned();
                format!("{name}: {field}")
            }));
        }
    }
    assert!(read > 20, "{read} documents");
    assert_eq!(found, OPEN);
}

// Verifies: PTY-001.
#[test]
fn a_personal_column_in_core_is_found() {
    let document = "| Package and schema | schema `x` in `core` |\n## 2. Data\n\
        | `payee` | text | `personal` |\n## 3. States\n";
    assert_eq!(outside_vault(document).len(), 1);
    let moved = document.replace("`core`", "`vault`");
    assert_eq!(outside_vault(&moved), Vec::<String>::new());
}
