// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-01, RC-02 and the place of examples (RC-05).

use std::collections::BTreeMap;

use super::Finding;
use crate::docs::{Documents, Row};

const CODES: [&str; 11] = ["U", "P", "M", "I", "C", "E", "S", "L", "F", "A", "R"];
const RISKS: [&str; 3] = ["High", "Medium", "Low"];
const STATUSES: [&str; 4] = ["SPEC", "WIP", "DONE", "WITHDRAWN"];
const KEY_WORDS: [&str; 5] = [
    "**MUST**",
    "**MUST NOT**",
    "**SHOULD**",
    "**SHOULD NOT**",
    "**MAY**",
];

pub(super) fn check(docs: &Documents, found: &mut Vec<Finding>) {
    let mut seen: BTreeMap<&str, &Row> = BTreeMap::new();
    for row in &docs.rows {
        if let Some(first) = seen.insert(&row.id, row) {
            let reason = format!("give this row an unused ID; {} has it too", first.file);
            found.push(at("RC-01", row, &reason));
        }
        place(docs, row, found);
        values(row, found);
    }
    let mut examples = BTreeMap::new();
    for example in &docs.examples {
        let (id, file, line) = (&example.id, &example.file, example.line);
        if examples.insert(id, line).is_some() {
            let reason = "give this example an unused letter";
            found.push(Finding::new("RC-05", file, line, id, reason));
        }
        let own = id.split_once('/').map_or(id.as_str(), |(row, _)| row);
        if seen.get(own).is_none_or(|row| row.file != *file) {
            let reason = "move the example to the file of its requirement row, or name a row";
            found.push(Finding::new("RC-05", file, line, id, reason));
        }
    }
}

fn at(check: &'static str, row: &Row, reason: &str) -> Finding {
    Finding::new(check, &row.file, row.line, &row.id, reason)
}

fn place(docs: &Documents, row: &Row, found: &mut Vec<Finding>) {
    let prefix = row.id.split_once('-').map_or("", |(p, _)| p);
    match docs.prefixes.get(prefix) {
        None => found.push(at("RC-01", row, "use a prefix of the module map")),
        Some(files) if !files.contains(&row.file) => {
            let files: Vec<&str> = files.iter().map(String::as_str).collect();
            let reason = format!("move the row to {}", files.join(" or "));
            found.push(at("RC-01", row, &reason));
        }
        Some(_) => {}
    }
}

fn values(row: &Row, found: &mut Vec<Finding>) {
    if row.codes.iter().any(|c| !CODES.contains(&c.as_str())) {
        let reason = "use only the codes U P M I C E S L F A R, separated by commas";
        found.push(at("RC-02", row, reason));
    }
    if !RISKS.contains(&row.risk.as_str()) {
        found.push(at("RC-02", row, "set the risk to High, Medium or Low"));
    }
    if !STATUSES.contains(&row.status.as_str()) {
        let reason = "set the status to SPEC, WIP, DONE or WITHDRAWN";
        found.push(at("RC-02", row, reason));
    }
    if row.status != "WITHDRAWN" && !KEY_WORDS.iter().any(|w| row.text.contains(w)) {
        found.push(at(
            "RC-02",
            row,
            "write the key word of the sentence in bold",
        ));
    }
}
