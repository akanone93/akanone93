// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `VER-005`: every code of `wallet/errors` stands in at least one test, or in a refused sample
//! of a module whose tests hold the module itself against all its samples.

use std::collections::BTreeSet;

use serde_json::Value;

use super::test_texts;
use crate::checks::Finding;
use crate::tree::{Tree, has_extension};

const RULE: &str = "VER-005";

/// Whether `text` holds `word` with no letter, digit or `_` behind it, and, unless the word
/// starts with `:`, none before it.
fn holds(text: &str, word: &str) -> bool {
    let inside = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text.get(..at).and_then(|t| t.chars().next_back());
        let after = text.get(at.saturating_add(word.len())..);
        (word.starts_with(':') || !before.is_some_and(inside))
            && !after.and_then(|t| t.chars().next()).is_some_and(inside)
    })
}

fn pascal(reason: &str) -> String {
    reason
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            let first: String = chars.next().into_iter().collect();
            first + &chars.as_str().to_ascii_lowercase()
        })
        .collect()
}

/// Whether a test holds the code: by number anywhere, or by name in a test of its module.
fn caused(tests: &[(&str, String)], module: &str, code: &str, reason: &str) -> bool {
    let variant = format!("::{}", pascal(reason));
    let general = format!("GeneralError{variant}");
    let folders = [format!("/modules/{module}/"), format!("/guard/{module}/")];
    tests.iter().any(|(path, text)| {
        holds(text, code)
            || if module == "general" {
                holds(text, &general)
            } else {
                folders.iter().any(|f| path.contains(f.as_str()))
                    && (holds(text, reason) || holds(text, &variant))
            }
    })
}

/// Whether a test of a module holds the module against its samples in this file.
fn runs_samples(text: &str) -> bool {
    const RUNS: [&str; 5] = [
        "suite::run(",
        "suite::run::<",
        "suite::run_only(",
        "= run::<",
        "run::<_",
    ];
    RUNS.iter().any(|call| text.contains(call))
}

/// What a module's tests may name as an exception: each line of its test files with a text in
/// quotes, but the arms that prepare a sample, and each line of a list that they include. The second value is the
/// same of the files alone that run the samples.
fn exceptions(tree: &Tree, tests: &[(&str, String)], folder: &str) -> (String, String) {
    let (mut all, mut running) = (String::new(), String::new());
    for (path, text) in tests.iter().filter(|(path, _)| path.starts_with(folder)) {
        let mut own: Vec<String> = text
            .lines()
            .filter(|line| line.contains('"') && !line.contains("\" =>"))
            .map(str::to_owned)
            .collect();
        let place = path.rsplit_once('/').map_or("", |(place, _)| place);
        for part in text.split("include_str!(\"").skip(1) {
            let name = part.split_once('"').map_or("", |(name, _)| name);
            if has_extension(name, "txt") {
                // A list that cannot be read excuses everything, so nothing counts.
                let list = tree.text(&format!("{place}/{name}"));
                own.push(list.unwrap_or_else(|| "*".to_owned()));
            }
        }
        let own = own.join("\n") + "\n";
        if runs_samples(text) {
            running.push_str(&own);
        }
        all.push_str(&own);
    }
    (all, running)
}

/// The codes that a sample of this module expects as its refusal, where a test of the module
/// runs the samples against the module and names neither the sample nor its operation as an
/// exception.
fn sampled(tree: &Tree, tests: &[(&str, String)], module: &str) -> BTreeSet<String> {
    let root = format!("wallet/backend/modules/{module}");
    let folder = format!("{root}/tests/");
    let cases = tree.files.get(&format!("{root}/cases.json"));
    let (excused, running) = exceptions(tree, tests, &folder);
    let (false, Some(cases)) = (running.is_empty(), cases) else {
        return BTreeSet::new();
    };
    let listed: BTreeSet<&str> = running
        .lines()
        .map(|line| line.trim().trim_matches(['"', ',', ' ']))
        .collect();
    let cases: Vec<Value> = serde_json::from_str(cases).unwrap_or_default();
    let mut codes = BTreeSet::new();
    for case in &cases {
        let field = |k: &str| case.get(k).and_then(Value::as_str).unwrap_or_default();
        let (name, operation) = (field("name"), field("operation"));
        let code = case.pointer("/refusal/code").and_then(Value::as_str);
        let excepted = excused.lines().any(|line| line == "*")
            || name.is_empty()
            || listed.contains(operation)
            || excused.contains(name);
        if let (Some(code), false) = (code, excepted) {
            codes.insert(code.to_owned());
        }
    }
    codes
}

/// Every code without a test, with its key `module code` for the list.
#[must_use]
pub fn findings(tree: &Tree) -> Vec<(String, Finding)> {
    let tests: Vec<(&str, String)> = test_texts(tree).collect();
    let mut found = Vec::new();
    for (path, text) in &tree.files {
        let Some(name) = path.strip_prefix("wallet/errors/") else {
            continue;
        };
        if name.contains('/') || !has_extension(name, "json") {
            continue;
        }
        let file: Value = serde_json::from_str(text).unwrap_or_default();
        let module = file.get("module").and_then(Value::as_str);
        let errors = file.get("errors").and_then(Value::as_array);
        let (Some(module), Some(errors)) = (module, errors) else {
            let reason = "the register of errors cannot be read";
            found.push((path.clone(), Finding::new(RULE, path, 0, name, reason)));
            continue;
        };
        let sampled = sampled(tree, &tests, module);
        for error in errors {
            let field = |k: &str| error.get(k).and_then(Value::as_str).unwrap_or_default();
            let (code, reason) = (field("code"), field("reason"));
            if code.is_empty() || !(sampled.contains(code) || caused(&tests, module, code, reason))
            {
                let finding = Finding::new(RULE, path, 0, code, "write a test that causes it");
                found.push((format!("{module} {code}"), finding));
            }
        }
    }
    found
}
