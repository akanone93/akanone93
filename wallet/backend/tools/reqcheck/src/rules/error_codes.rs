// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `VER-005`: every code of `wallet/errors` stands in at least one test.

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
        for error in errors {
            let field = |k: &str| error.get(k).and_then(Value::as_str).unwrap_or_default();
            let (code, reason) = (field("code"), field("reason"));
            if code.is_empty() || !caused(&tests, module, code, reason) {
                let finding = Finding::new(RULE, path, 0, code, "write a test that causes it");
                found.push((format!("{module} {code}"), finding));
            }
        }
    }
    found
}
