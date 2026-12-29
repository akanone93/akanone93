// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `ARC-097`: the declaration of an operation names its steps, and never two movements. What a
//! step that speaks of money does stands in `wallet/registers/money-steps.tsv`; a step that is
//! not there fails, so that nobody adds a second movement unseen.

use std::collections::BTreeMap;

use crate::checks::Finding;
use crate::tree::Tree;

const RULE: &str = "ARC-097";
const REGISTER: &str = "wallet/registers/money-steps.tsv";
/// Words of a step that speaks of money.
const MONEY: [&str; 17] = [
    "movement",
    "pay",
    "refund",
    "charge",
    "post",
    "book",
    "repay",
    "disburse",
    "redeem",
    "collect",
    "collection",
    "money",
    "drawdown",
    "credit",
    "debit",
    "transfer",
    "payout",
];
/// First words with which money is only spoken of: something is stored, checked or shown.
const ONLY_SAID: [&str; 6] = ["prepare", "check", "stop", "add", "register", "number"];

/// The value of a field of a declaration, up to the comma that ends it.
fn field<'a>(block: &'a str, name: &str) -> Option<&'a str> {
    let rest = block.split_once(&format!("{name}: "))?.1;
    Some(rest.split_once(",\n").map_or(rest, |(value, _)| value))
}

fn quoted(text: &str) -> impl Iterator<Item = &str> {
    text.split('"').skip(1).step_by(2)
}

/// Every declared operation with its file, whether it changes something, and its steps.
fn declared(tree: &Tree) -> Vec<(&str, &str, bool, Vec<&str>)> {
    let mut all = Vec::new();
    for (path, text) in &tree.files {
        if !path.ends_with("/src/interface/operations.rs") {
            continue;
        }
        for block in text.split(": Operation = Operation {").skip(1) {
            let block = block.split_once("\n};").map_or(block, |(block, _)| block);
            let name = field(block, "full_name").and_then(|f| quoted(f).next());
            let Some(name) = name else { continue };
            let reads = field(block, "effect").is_some_and(|e| e.ends_with("Reads"));
            let steps = field(block, "steps").map_or(Vec::new(), |s| quoted(s).collect());
            all.push((path.as_str(), name, !reads, steps));
        }
    }
    all
}

fn speaks_of_money(step: &str) -> bool {
    let mut words = step.split('_');
    let first = words.next().unwrap_or_default();
    let money = |word: &str| MONEY.contains(&word);
    money(first) || (!ONLY_SAID.contains(&first) && words.next_back().is_some_and(money))
}

/// What breaks the rule.
#[must_use]
pub fn findings(tree: &Tree) -> Vec<Finding> {
    let text = tree.text(REGISTER).unwrap_or_default();
    let mut listed: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let mut cells = line.split('\t');
        if let (Some(op), Some(step), Some(kind)) = (cells.next(), cells.next(), cells.next()) {
            listed.insert((op, step), kind);
        }
    }
    let mut found = Vec::new();
    for (path, name, changes, steps) in declared(tree) {
        let mut told = |step: &str, why: &str| {
            found.push(Finding::new(RULE, path, 0, &format!("{name} {step}"), why));
        };
        if changes && steps.is_empty() {
            told("", "an operation that changes something names its steps");
        }
        let mut moves = 0_usize;
        for step in steps {
            match listed.remove(&(name, step)) {
                Some("moves") => moves = moves.saturating_add(1),
                Some("part") => {}
                Some(_) => told(step, "say \"moves\" or \"part\""),
                None if speaks_of_money(step) => {
                    told(
                        step,
                        "list the step in money-steps.tsv: does it start a movement?",
                    );
                }
                None => {}
            }
        }
        if moves > 1 {
            told(
                "",
                "two movements for one confirmation: make one, or a container",
            );
        }
    }
    let gone = listed.keys().map(|(op, step)| {
        Finding::new(
            RULE,
            REGISTER,
            0,
            &format!("{op} {step}"),
            "no operation has this step",
        )
    });
    found.extend(gone);
    found
}
