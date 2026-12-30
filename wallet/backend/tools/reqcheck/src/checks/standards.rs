// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-13: every control of a standard has an entry (`SCR-001`). RC-14: every requirement
//! of the threat table exists and, for a release, is `DONE`.

use std::collections::BTreeMap;

use serde_json::Value;

use super::Finding;
use super::table_of::{all, at, marks};
use crate::docs::Documents;
use crate::plan::expand;
use crate::tree::Tree;

const FOLDER: &str = "wallet/test/security/standards/";
const SECURITY: &str = "wallet/docs/security.md";

pub(super) fn check(tree: &Tree, docs: &Documents, strict: bool, found: &mut Vec<Finding>) {
    let done = docs
        .rows
        .iter()
        .any(|r| r.id == "SCR-001" && r.status == "DONE");
    let rows: BTreeMap<&str, &str> = docs
        .rows
        .iter()
        .map(|r| (r.id.as_str(), r.status.as_str()))
        .collect();
    for placed in all(tree, "security.md") {
        let table = &placed.table;
        if table.starts(&["Standard", "Version"]) {
            for (line, cells) in &table.rows {
                for file in cells.last().map_or_else(Vec::new, |c| marks(c)) {
                    standard(tree, &file, *line, strict || done, found);
                }
            }
        }
        if table.starts(&["No.", "Threat"]) {
            for (line, cells) in &table.rows {
                for id in expand(at(cells, 4)) {
                    let reason = match rows.get(id.as_str()) {
                        None => "name a requirement that exists",
                        Some(status) if strict && *status != "DONE" => "not DONE for a release",
                        Some(_) => continue,
                    };
                    found.push(Finding::new("RC-14", SECURITY, *line, &id, reason));
                }
            }
        }
    }
}

/// The list of controls of a standard stands beside its mapping file as `*.controls.json`.
fn standard(tree: &Tree, file: &str, line: usize, required: bool, found: &mut Vec<Finding>) {
    let stem = file.trim_end_matches(".json");
    let mapping = read(tree, &format!("{FOLDER}{file}"));
    let controls = read(tree, &format!("{FOLDER}{stem}.controls.json"));
    let mut add = |id: &str, reason: &str| {
        found.push(Finding::new("RC-13", SECURITY, line, id, reason));
    };
    if mapping.is_none() && controls.is_none() {
        if required {
            add(file, "add the mapping file and the list of controls");
        }
        return;
    }
    let (Some(Value::Array(mapping)), Some(Value::Array(controls))) = (mapping, controls) else {
        add(
            file,
            "give a mapping file and a list of controls, each a JSON array",
        );
        return;
    };
    for control in &controls {
        let Some(name) = control.as_str() else {
            add(file, "list every control as a text");
            continue;
        };
        let entry = mapping
            .iter()
            .find(|e| e.get("control").and_then(Value::as_str) == Some(name));
        let reason = match entry {
            None => "add an entry for this control",
            Some(entry) if !complete(entry) => "give requirements and evidence, or the reason",
            Some(_) => continue,
        };
        add(&format!("{stem} {name}"), reason);
    }
}

fn read(tree: &Tree, path: &str) -> Option<Value> {
    let text = tree.text(path)?;
    Some(serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn complete(entry: &Value) -> bool {
    let filled = |key: &str| match entry.get(key) {
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::String(s)) => !s.trim().is_empty(),
        _ => false,
    };
    match entry.get("applies").and_then(Value::as_str) {
        Some("no") => filled("reason"),
        Some("yes" | "platform") => filled("requirements") && filled("evidence"),
        _ => false,
    }
}
