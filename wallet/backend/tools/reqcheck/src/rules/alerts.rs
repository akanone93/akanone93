// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `QLT-043`: every alert of a program has a row in `docs/runbooks.md` with its effect on
//! customers and a first step, and every row belongs to an alert.

use std::collections::BTreeMap;

use crate::checks::Finding;
use crate::tree::{Tree, has_extension};

const RULE: &str = "QLT-043";
const RUNBOOKS: &str = "wallet/docs/runbooks.md";
const CALLS: [&str; 3] = ["raise(", "alert(", "alert_person("];

/// The text up to the bracket that closes what has been opened before it.
fn arguments(text: &str) -> &str {
    let mut open = 1_usize;
    for (at, sign) in text.char_indices() {
        match sign {
            '(' => open = open.saturating_add(1),
            ')' => open = open.saturating_sub(1),
            _ => {}
        }
        if open == 0 {
            return text.get(..at).unwrap_or(text);
        }
    }
    text
}

fn is_code(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphabetic() || "_.".contains(c))
}

/// A code as the runbooks name it: with its module, unless it names one itself.
fn named(module: &str, code: &str) -> String {
    if code.contains('.') {
        code.to_owned()
    } else {
        format!("{module}.{code}")
    }
}

fn literals(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    let words: Vec<&str> = text.split('"').skip(1).step_by(2).collect();
    words.into_iter().filter(|t| is_code(t))
}

/// The alerts that one source raises.
fn raised(module: &str, text: &str, found: &mut Vec<String>) {
    for call in CALLS {
        for (before, _) in text.match_indices(call) {
            let (head, rest) = text.split_at(before);
            let part_of_a_word = head.ends_with(|c: char| c.is_alphanumeric() || c == '_');
            if part_of_a_word || head.ends_with("fn ") {
                continue;
            }
            let inner = arguments(rest.get(call.len()..).unwrap_or_default());
            // A code with its module stands first; otherwise the last word is the code.
            let mut codes = literals(inner);
            let first = codes.next();
            let whole = first.filter(|c| c.contains('.'));
            let last = codes.next_back().filter(|c| !c.contains('.'));
            let last = whole.or(last).or(first);
            found.extend(last.map(|code| named(module, code)));
        }
    }
    for kind in ["pub enum Alert {", "pub enum Alarm {"] {
        let Some((_, rest)) = text.split_once(kind) else {
            continue;
        };
        let body = rest.split_once("\n}").map_or(rest, |(body, _)| body);
        for line in body.lines().filter_map(|l| l.strip_prefix("    ")) {
            let name: String = line
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect();
            if name.starts_with(|c: char| c.is_ascii_uppercase()) {
                found.push(named(module, &name));
            }
        }
    }
    for body in text.split("Alert {").skip(1) {
        let body = body.split_once('}').map_or(body, |(body, _)| body);
        let reason = body.split_once("reason: \"");
        let reason = reason.and_then(|(_, rest)| rest.split_once('"'));
        let reason = reason.filter(|(code, _)| is_code(code));
        found.extend(reason.map(|(code, _)| named(module, code)));
    }
}

fn module(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("wallet/backend/")?;
    let rest = ["modules/", "parts/", "kit/program/"]
        .iter()
        .find_map(|p| rest.strip_prefix(p))?;
    let ours = path.contains("/src/")
        && has_extension(path, "rs")
        && !path.contains("test")
        && !path.contains("/interface/");
    ours.then(|| rest.split('/').next().unwrap_or(rest))
}

/// What breaks the rule.
#[must_use]
pub fn findings(tree: &Tree) -> Vec<Finding> {
    let mut alerts: BTreeMap<String, &str> = BTreeMap::new();
    for (path, text) in &tree.files {
        if let Some(module) = module(path) {
            let mut codes = Vec::new();
            raised(module, text, &mut codes);
            alerts.extend(codes.into_iter().map(|code| (code, path.as_str())));
        }
    }
    let mut found = Vec::new();
    let text = tree.files.get(RUNBOOKS).map_or("", String::as_str);
    for line in text.lines().filter_map(|l| l.strip_prefix("| `")) {
        let mut cells = line.split(" | ").map(str::trim);
        let code = cells.next().unwrap_or_default().trim_end_matches('`');
        let full = cells.by_ref().take(3).filter(|cell| cell.len() > 3).count();
        if full < 3 {
            found.push(Finding::new(
                RULE,
                RUNBOOKS,
                0,
                code,
                "give effect, first step and link",
            ));
        }
        // Those two are told by the jobs, whose effects stand in their register.
        if alerts.remove(code).is_none() && !code.starts_with("jobs.") {
            found.push(Finding::new(
                RULE,
                RUNBOOKS,
                0,
                code,
                "no program raises this",
            ));
        }
    }
    let missing = alerts
        .iter()
        .map(|(code, path)| Finding::new(RULE, path, 0, code, "write its row in docs/runbooks.md"));
    found.extend(missing);
    found
}
