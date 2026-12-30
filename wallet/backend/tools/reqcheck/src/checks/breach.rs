// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-17: everything that can be taken has a row in the breach analysis, and no
//! measurement of this commit exceeds its row.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Finding;
use super::table_of::{all, at, marks};
use crate::docs::table::prose;
use crate::evidence::Evidence;
use crate::tree::Tree;

const CHECK: &str = "RC-17";
const BREACH: &str = "wallet/docs/breach-analysis.md";

pub(super) fn check(tree: &Tree, evidence: &Evidence, strict: bool, found: &mut Vec<Finding>) {
    let Some(text) = tree.files.get(BREACH) else {
        return;
    };
    let rows: Vec<&str> = prose(text)
        .map(|(_, l)| l)
        .filter(|l| l.starts_with('|'))
        .collect();
    let named = |name: &str| {
        // The rows of the service modules are the rows of the part `service`.
        let name = match name {
            "pin" => "PIN service",
            "service" if text.contains("Work: the service modules") => return true,
            other => other,
        };
        let mark = format!("`{name}`");
        rows.iter()
            .any(|r| r.contains(&mark) || r.contains(&format!("| {name} ")))
    };
    for (kind, name, file, line) in things(tree) {
        if !named(&name) {
            let reason = format!("give this {kind} a row in the breach analysis");
            found.push(Finding::new(CHECK, &file, line, &name, &reason));
        }
    }
    measured(&rows, evidence, strict, found);
}

/// Modules, parts, keys, staff roles, external systems and movement types.
fn things(tree: &Tree) -> Vec<(&'static str, String, String, usize)> {
    let mut things = Vec::new();
    let mut seen = BTreeSet::new();
    for placed in all(tree, "") {
        let (file, table) = (&placed.file, &placed.table);
        let name = file.rsplit('/').next().unwrap_or_default();
        let (kind, column) = if name == "module-map.md" && table.starts(&["Module", "Prefix"]) {
            ("module", 2)
        } else if name == "architecture.md" && table.starts(&["Zone", "Part"]) {
            ("part", 1)
        } else if name == "security.md" && table.starts(&["No.", "Key"]) {
            ("key", 0)
        } else if name == "operations.md" && table.starts(&["Role"]) {
            ("staff role", 0)
        } else if name == "connectors.md" && table.starts(&["Section", "Type"]) {
            ("external system", 1)
        } else if name == "movement.md" && table.starts(&["Type", "Flow"]) {
            ("movement type", 0)
        } else {
            continue;
        };
        for (line, cells) in &table.rows {
            let cell = at(cells, column);
            let mut names = marks(cell);
            if kind == "key" && names.is_empty() {
                names.push(cell.to_owned());
            }
            if kind == "module" {
                names.truncate(1);
            }
            for name in names {
                if seen.insert((kind, name.clone())) {
                    things.push((kind, name, file.clone(), *line));
                }
            }
        }
    }
    things
}

/// `breach.json` of this commit: an array of `{"part": name, "exceeded": false}`.
fn measured(rows: &[&str], evidence: &Evidence, strict: bool, found: &mut Vec<Finding>) {
    let Some(measurements) = &evidence.breach else {
        if strict {
            let reason = "run the intruders: there is no breach.json of this commit";
            found.push(Finding::new(CHECK, BREACH, 0, "breach.json", reason));
        }
        return;
    };
    for row in rows {
        let Some(part) = row
            .split('|')
            .nth(1)
            .and_then(|c| marks(c).into_iter().next())
        else {
            continue;
        };
        if row.split('|').count() < 7 {
            continue;
        }
        let of_part = |m: &&Value| m.get("part").and_then(Value::as_str) == Some(part.as_str());
        let within = |m: &Value| m.get("exceeded").and_then(Value::as_bool) == Some(false);
        let mut mine = measurements.iter().filter(of_part).peekable();
        if mine.peek().is_none() || !mine.all(within) {
            let reason = "measure the intruder in this part; its damage must not exceed the row";
            found.push(Finding::new(CHECK, BREACH, 0, &part, reason));
        }
    }
}
