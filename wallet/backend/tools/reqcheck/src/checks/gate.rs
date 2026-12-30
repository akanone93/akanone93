// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-03 to RC-06, RC-12 and RC-15: what a row needs before it counts as proven.

use std::collections::BTreeMap;

use super::Finding;
use crate::docs::{Documents, Row};
use crate::evidence::{Evidence, Outcome, TestRef};

pub(super) fn check(docs: &Documents, evidence: &Evidence, strict: bool, found: &mut Vec<Finding>) {
    for row in &docs.rows {
        if row.status == "DONE" {
            proven(docs, evidence, row, found);
        } else if strict && row.status != "WITHDRAWN" {
            let reason = "prove the row and set it to DONE";
            found.push(Finding::new("RC-03", &row.file, row.line, &row.id, reason));
        }
    }
    unknown(docs, evidence, found);
    if strict {
        scenarios(docs, evidence, found);
    }
}

fn proven(docs: &Documents, evidence: &Evidence, row: &Row, found: &mut Vec<Finding>) {
    let mut add = |check, reason: String| {
        found.push(Finding::new(check, &row.file, row.line, &row.id, &reason));
    };
    for code in &row.codes {
        if code == "R" {
            if !evidence.reviewed(&row.id) {
                add("RC-03", "add a review record for the code R".to_owned());
            }
            continue;
        }
        let tests: Vec<&TestRef> = evidence
            .tests
            .iter()
            .filter(|t| t.code == *code && t.proves(&row.id))
            .collect();
        let outcomes: Vec<Option<Outcome>> = tests.iter().map(|t| evidence.outcome(t)).collect();
        if tests.is_empty() {
            add("RC-03", format!("write a test for the code {code}"));
        } else if outcomes.contains(&Some(Outcome::Failed)) {
            add(
                "RC-03",
                format!("repair the failed test of the code {code}"),
            );
        } else if !outcomes.contains(&Some(Outcome::Passed)) {
            let what = "it was skipped, is in quarantine or has no result of this commit";
            add("RC-04", format!("run a test of the code {code}: {what}"));
        }
    }
    if row.risk == "High" && !evidence.reviewed(&row.id) {
        let reason = "add a review record of a separate session without an open finding";
        add("RC-12", reason.to_owned());
    }
    let own = format!("{}/", row.id);
    for example in docs.examples.iter().filter(|e| e.id.starts_with(&own)) {
        let passed = evidence.tests.iter().any(|t| {
            t.examples.contains(&example.id) && evidence.outcome(t) == Some(Outcome::Passed)
        });
        if !passed {
            let reason = "add a passing test under the ID of the example";
            let (file, line) = (&example.file, example.line);
            found.push(Finding::new("RC-05", file, line, &example.id, reason));
        }
    }
}

fn unknown(docs: &Documents, evidence: &Evidence, found: &mut Vec<Finding>) {
    let rows: BTreeMap<&str, &str> = docs
        .rows
        .iter()
        .map(|r| (r.id.as_str(), r.status.as_str()))
        .collect();
    let live = |id: &str| rows.get(id).is_some_and(|s| *s != "WITHDRAWN");
    for test in &evidence.tests {
        let ids = test.ids.iter().filter(|id| !live(id));
        let examples = test.examples.iter().filter(|e| {
            let row = e.split_once('/').map_or("", |(row, _)| row);
            !live(row) || !docs.examples.iter().any(|x| x.id == **e)
        });
        for id in ids.chain(examples) {
            let reason = "name a requirement or example that exists and is not withdrawn";
            found.push(Finding::new("RC-06", &test.file, test.line, id, reason));
        }
    }
}

fn scenarios(docs: &Documents, evidence: &Evidence, found: &mut Vec<Finding>) {
    for (id, file, line) in &docs.scenarios {
        if !evidence.tests.iter().any(|t| t.scenarios.contains(id)) {
            let reason = "write a test that names this ID";
            found.push(Finding::new("RC-15", file, *line, id, reason));
        }
    }
}
