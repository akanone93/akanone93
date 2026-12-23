// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the program writes: findings, the counts by module and the matrix.

use std::collections::BTreeMap;
use std::io::{self, Write};

use crate::checks::Finding;
use crate::docs::{Documents, Kind};
use crate::evidence::{Evidence, Outcome};

/// Writes one line for each finding.
///
/// # Errors
/// Refuses nothing itself; passes on a failed write.
pub fn findings(out: &mut dyn Write, found: &[Finding]) -> io::Result<()> {
    for f in found {
        writeln!(
            out,
            "{}:{} {} {}: {}",
            f.file, f.line, f.check, f.id, f.reason
        )?;
    }
    writeln!(out, "{} findings", found.len())
}

/// The findings as JSON, in their order.
#[must_use]
pub fn json(found: &[Finding]) -> String {
    let list: Vec<serde_json::Value> = found
        .iter()
        .map(|f| {
            serde_json::json!({
                "file": f.file, "line": f.line, "check": f.check,
                "id": f.id, "reason": f.reason,
            })
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// The matrix of requirements as CSV, sorted by ID.
#[must_use]
pub fn matrix(docs: &Documents, evidence: &Evidence) -> String {
    let mut lines = BTreeMap::new();
    for row in &docs.rows {
        let tests: Vec<_> = evidence
            .tests
            .iter()
            .filter(|t| t.proves(&row.id))
            .collect();
        let names: Vec<&str> = tests.iter().map(|t| t.name.as_str()).collect();
        let passed = tests
            .iter()
            .filter(|t| evidence.outcome(t) == Some(Outcome::Passed))
            .count();
        lines.insert(
            row.id.as_str(),
            format!(
                "{},{},{},{},{},{passed}/{},{}\n",
                row.id,
                row.risk,
                row.status,
                row.codes.join(" "),
                names.join(" "),
                tests.len(),
                if evidence.reviewed(&row.id) {
                    "yes"
                } else {
                    "no"
                },
            ),
        );
    }
    let mut csv = "ID,risk,status,codes,tests,passed,review\n".to_owned();
    csv.extend(lines.into_values());
    csv
}

/// Writes the rows by module and state, and the counted totals.
///
/// # Errors
/// Refuses nothing itself; passes on a failed write.
pub fn summary(out: &mut dyn Write, docs: &Documents) -> io::Result<()> {
    let mut modules: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for row in &docs.rows {
        let prefix = row.id.split_once('-').map_or("", |(p, _)| p);
        let count = modules.entry((prefix, row.status.as_str())).or_default();
        *count = count.saturating_add(1);
    }
    for ((prefix, status), count) in modules {
        writeln!(out, "{prefix} {status} {count}")?;
    }
    let live = docs.rows.iter().filter(|r| r.status != "WITHDRAWN").count();
    let of = |kind| docs.definitions.iter().filter(|d| d.kind == kind).count();
    writeln!(
        out,
        "rows {live}, examples {}, operations {}, errors {}, events {}, settings {}, permissions {}, rights {}",
        docs.examples.len(),
        of(Kind::Operation),
        of(Kind::Error),
        of(Kind::Event),
        of(Kind::Setting),
        of(Kind::Permission),
        of(Kind::Right),
    )
}
