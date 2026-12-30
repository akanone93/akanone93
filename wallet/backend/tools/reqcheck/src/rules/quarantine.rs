// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `VER-131` and `VER-132`: a test is switched off only through the register
//! `wallet/test/suites/quarantine.json`, for at most 7 days, with an issue, and never a test of
//! money, identity or access.

use serde_json::Value;

use super::{is_own, is_source};
use crate::checks::Finding;
use crate::docs::Documents;
use crate::evidence::{Evidence, TestRef};
use crate::tree::{Tree, has_extension};

const REGISTER: &str = "wallet/test/suites/quarantine.json";
/// Days that a test may stay in quarantine.
const DAYS: i64 = 7;
/// Prefixes of requirements that concern neither money nor identity nor access. Every other
/// prefix is taken to concern one of them.
const HARMLESS: [&str; 2] = ["INS", "UIX"];

/// A switched-off test: its file, function and line.
struct Off<'a> {
    file: &'a str,
    name: String,
    line: usize,
}

fn function(line: &str) -> Option<&str> {
    let rest = line.split_once("fn ")?.1;
    rest.split(['(', '<']).next()
}

fn switched_off(tree: &Tree) -> Vec<Off<'_>> {
    let mut found = Vec::new();
    for (file, text) in &tree.files {
        if !is_source(file) || is_own(file) {
            continue;
        }
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        for (number, line) in (1_usize..).zip(&lines) {
            let rust = line.starts_with("#[ignore")
                || (line.starts_with("#[cfg_attr") && line.contains("ignore"));
            let other = [".skip(", ".fixme(", "skip: true"]
                .iter()
                .any(|m| line.contains(m))
                && (file.contains("test") || file.contains("/e2e/"))
                && !has_extension(file, "rs");
            let name = if rust {
                lines.iter().skip(number).find_map(|l| function(l))
            } else {
                other.then_some(*line)
            };
            if let Some(name) = name {
                found.push(Off {
                    file,
                    name: name.to_owned(),
                    line: number,
                });
            }
        }
    }
    found
}

/// Days since 1970 of a day written `YYYY-MM-DD`.
#[must_use]
pub fn day_number(text: &str) -> Option<i64> {
    let mut parts = text.split('-').map(str::parse::<i64>);
    let (year, month, day) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    let valid = (2000..3000).contains(&year) && (1..=12).contains(&month);
    if parts.next().is_some() || !valid || !(1..=31).contains(&day) {
        return None;
    }
    // Years that begin in March put the leap day last.
    let year = year.checked_sub(i64::from(month < 3))?;
    let month = month.checked_add(9)?.checked_rem(12)?;
    let of_year = month.checked_mul(153)?.checked_add(2)?.checked_div(5)?;
    let leaps = year.checked_div(4)?.checked_sub(year.checked_div(100)?)?;
    year.checked_mul(365)?
        .checked_add(leaps)?
        .checked_add(year.checked_div(400)?)?
        .checked_add(of_year)?
        .checked_add(day)?
        .checked_sub(719_469)
}

fn field<'a>(entry: &'a Value, key: &str) -> &'a str {
    entry.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Why this entry of the quarantine is not accepted.
fn refused(entry: &Value, tests: &[TestRef], docs: &Documents, today: i64) -> Option<&'static str> {
    if field(entry, "issue").trim().is_empty() {
        return Some("name the issue");
    }
    let Some(age) = day_number(field(entry, "day")).and_then(|d| today.checked_sub(d)) else {
        return Some("state the day as YYYY-MM-DD");
    };
    if !(0..=DAYS).contains(&age) {
        return Some("7 days in quarantine are over: repair the test of the named issue");
    }
    let (file, name) = (field(entry, "file"), field(entry, "test"));
    let ids: Vec<&String> = tests
        .iter()
        .filter(|t| t.file == file && t.name == name)
        .flat_map(|t| t.ids.iter().chain(&t.examples))
        .collect();
    let harmless = |id: &String| {
        let row = id.split('/').next().unwrap_or_default();
        HARMLESS.iter().any(|p| row.split('-').next() == Some(*p))
            && !docs.rows.iter().any(|r| r.id == row && r.risk == "High")
    };
    if ids.is_empty() || !ids.into_iter().all(harmless) {
        return Some("a test of money, identity or access is never put into quarantine");
    }
    None
}

/// Every switched-off test outside the register and every entry that is not accepted.
/// The register holds `quarantined` and `notRun`, the tests that are no checks of a change.
#[must_use]
pub fn findings(tree: &Tree, today: i64) -> Vec<Finding> {
    let text = tree.files.get(REGISTER).map_or("{}", String::as_str);
    let Ok(register) = serde_json::from_str::<Value>(text) else {
        let reason = "the register cannot be read";
        return vec![Finding::new("VER-131", REGISTER, 0, "register", reason)];
    };
    let list = |key: &str| register.get(key).and_then(Value::as_array);
    let quarantined = list("quarantined").cloned().unwrap_or_default();
    let not_run = list("notRun").cloned().unwrap_or_default();
    let off = switched_off(tree);
    let names = |e: &Value, o: &Off<'_>| field(e, "file") == o.file && field(e, "test") == o.name;
    let mut found: Vec<Finding> = off
        .iter()
        .filter(|o| !quarantined.iter().chain(&not_run).any(|e| names(e, o)))
        .map(|o| {
            let reason = "a test is switched off outside the register";
            Finding::new("VER-131", o.file, o.line, &o.name, reason)
        })
        .collect();
    let docs = Documents::read(tree);
    let tests = Evidence::read(tree, &[], None).map(|e| e.tests);
    let tests = tests.unwrap_or_default();
    for entry in quarantined.iter().chain(&not_run) {
        let name = field(entry, "test");
        if !off.iter().any(|o| names(entry, o)) {
            let reason = "remove the entry, the test is not switched off";
            found.push(Finding::new("VER-131", REGISTER, 0, name, reason));
        }
    }
    for entry in &quarantined {
        if let Some(reason) = refused(entry, &tests, &docs, today) {
            let name = field(entry, "test");
            found.push(Finding::new("VER-132", REGISTER, 0, name, reason));
        }
    }
    found
}
