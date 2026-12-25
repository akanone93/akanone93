// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-10: module files have the sections and columns of the conventions.

use super::Finding;
use crate::docs::table::{Table, prose, section_name, tables};
use crate::tree::Tree;
use crate::tree::has_extension;

const MODULES: &str = "wallet/docs/modules/";

const SECTIONS: [&str; 13] = [
    "Scope",
    "Data",
    "States",
    "Requirements",
    "Operations",
    "Events",
    "Errors",
    "Settings",
    "Permissions",
    "App pages",
    "Portal pages",
    "Acceptance examples",
    "Decisions taken here",
];

const COLUMNS: [(&str, &[&str]); 9] = [
    ("Data", &["Field|Type|Notes"]),
    ("Operations", &["Operation|Caller|Purpose|Approval"]),
    ("Events", &["Event|When|Content"]),
    ("Errors", &["Code|Reason|When|Customer sees"]),
    ("Settings", &["Key|Default|Bounds|Set by|Change"]),
    (
        "Permissions",
        &["Permission|Allows|Operations", "Right|Allows|Operations"],
    ),
    ("App pages", &["Plugin / page|Purpose|Guard|Special states"]),
    ("Acceptance examples", &["ID|Given|When|Then"]),
    (
        "Decisions taken here",
        &["Decision|Reason|How to change it"],
    ),
];

pub(super) fn check(tree: &Tree, found: &mut Vec<Finding>) {
    for (path, text) in &tree.files {
        if path.starts_with(MODULES) && has_extension(path, "md") {
            sections(path, text, found);
            for table in tables(text) {
                columns(path, &table, found);
            }
        }
    }
}

fn sections(path: &str, text: &str, found: &mut Vec<Finding>) {
    let have: Vec<(usize, String)> = prose(text)
        .filter_map(|(n, l)| section_name(l).map(|s| (n, s)))
        .collect();
    let first = have.first().map_or(usize::MAX, |(n, _)| *n);
    if !tables(text).iter().any(|t| t.line < first) {
        let reason = "begin the file with the header table";
        found.push(Finding::new("RC-10", path, 1, "header", reason));
    }
    let mut wanted = SECTIONS.iter().peekable();
    let mut explained = false;
    for (line, name) in &have {
        if wanted.peek().is_some_and(|w| **w == name.as_str()) {
            wanted.next();
        } else if wanted.peek() == Some(&&"Requirements") && !explained {
            explained = true;
        } else if wanted.peek().is_some() {
            let next = wanted.peek().map_or("", |w| **w);
            let reason = format!("put the section \"{next}\" here");
            found.push(Finding::new("RC-10", path, *line, name, &reason));
            return;
        }
    }
    if let Some(missing) = wanted.next() {
        let reason = "add the section; a section without content says \"None.\"";
        found.push(Finding::new("RC-10", path, 0, missing, reason));
    }
}

fn columns(path: &str, table: &Table, found: &mut Vec<Finding>) {
    let Some((_, allowed)) = COLUMNS.iter().find(|(s, _)| *s == table.section) else {
        return;
    };
    let header = table.header.join("|");
    if !allowed.contains(&header.as_str()) {
        let reason = format!("use the columns {}", allowed.join(" or "));
        found.push(Finding::new(
            "RC-10",
            path,
            table.line,
            &table.section,
            &reason,
        ));
    }
}
