// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The `Verifies:` and `Example:` lines of test sources.

use super::junit::Case;
use crate::docs::{is_example_id, is_id, is_scenario};
use crate::tree::Tree;
use crate::tree::has_extension;

/// A test of a source file and what it says it proves.
#[derive(Debug, Clone, Default)]
pub struct TestRef {
    /// Requirement IDs.
    pub ids: Vec<String>,
    /// Example IDs.
    pub examples: Vec<String>,
    /// Journeys, faults, load profiles and invariants.
    pub scenarios: Vec<String>,
    /// The one verification code that the test counts for.
    pub code: String,
    /// Source file.
    pub file: String,
    /// Line of the naming comment.
    pub line: usize,
    /// Function or description of the test.
    pub name: String,
    /// Crate of a Rust test; empty otherwise.
    pub package: String,
    /// Whether the source switches the test off.
    pub ignored: bool,
}

impl TestRef {
    /// Whether the test names the requirement or one of its examples.
    #[must_use]
    pub fn proves(&self, id: &str) -> bool {
        let own = format!("{id}/");
        self.ids.iter().any(|i| i == id) || self.examples.iter().any(|e| e.starts_with(&own))
    }

    /// Whether the case of a report is this test.
    #[must_use]
    pub fn ran_as(&self, case: &Case) -> bool {
        if !has_extension(&self.file, "rs") {
            return !self.name.is_empty() && case.name.ends_with(&self.name);
        }
        let mut class = case.class.split("::");
        let same_crate = class.next() == Some(self.package.as_str());
        let stem = stem(&self.file);
        let same_place = if self.file.contains("/tests/") {
            class.next() == Some(stem)
        } else {
            matches!(stem, "lib" | "main" | "mod") || case.name.split("::").any(|s| s == stem)
        };
        same_crate && same_place && case.name.rsplit("::").next() == Some(self.name.as_str())
    }
}

fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.split_once('.').map_or(name, |(stem, _)| stem)
}

fn comment(path: &str) -> Option<&'static str> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let kind = name.rsplit_once('.').map_or(name, |(_, e)| e);
    match kind {
        "rs" | "ts" | "tsx" | "dart" | "js" => Some("//"),
        "tla" => Some("\\*"),
        "mk" | "sh" | "toml" | "Makefile" => Some("#"),
        _ => None,
    }
}

/// Every test of the tree that carries a naming comment.
pub(super) fn tests(tree: &Tree) -> Vec<TestRef> {
    let mut tests = Vec::new();
    for (path, text) in &tree.files {
        let Some(mark) = comment(path) else { continue };
        let lines: Vec<&str> = text.lines().collect();
        let mut pending: Option<TestRef> = None;
        let mut module = "";
        for (number, line) in (1_usize..).zip(&lines) {
            let line = line.trim();
            if let Some(name) = line.strip_suffix('{').and_then(module_name) {
                module = name;
            }
            if let Some(said) = line.strip_prefix(mark) {
                named(said, path, number, &mut pending);
            } else if let Some(test) = pending.as_mut() {
                if line.starts_with("#[") || line.is_empty() {
                    test.ignored |= line.starts_with("#[ignore");
                } else {
                    finish(test, line, module, tree);
                    tests.extend(pending.take());
                }
            }
        }
        tests.extend(pending);
    }
    tests
}

fn module_name(line: &str) -> Option<&str> {
    let line = line.trim_end();
    let line = line.strip_prefix("pub ").unwrap_or(line);
    line.strip_prefix("mod ")
}

/// Takes the IDs of a comment that begins with `Verifies:` or `Example:`.
fn named(said: &str, path: &str, number: usize, pending: &mut Option<TestRef>) {
    let said = said.trim_start_matches('/').trim_start();
    let Some(list) = said
        .strip_prefix("Verifies:")
        .or_else(|| said.strip_prefix("Example:"))
    else {
        return;
    };
    let test = pending.get_or_insert_with(|| TestRef {
        file: path.to_owned(),
        line: number,
        ..TestRef::default()
    });
    let (list, code) = list.split_once('(').unwrap_or((list, ""));
    if let Some((code, _)) = code.split_once(')') {
        code.trim().clone_into(&mut test.code);
    }
    for word in list.split([',', ' ']) {
        let word = word.trim_matches(['.', '`']);
        if is_id(word) {
            test.ids.push(word.to_owned());
        } else if is_example_id(word) {
            test.examples.push(word.to_owned());
        } else if is_scenario(word) {
            test.scenarios.push(word.to_owned());
        }
    }
}

/// Sets name, code and crate from the first line of code under the comment.
fn finish(test: &mut TestRef, line: &str, module: &str, tree: &Tree) {
    test.name = if has_extension(&test.file, "rs") {
        let after = line.split_once("fn ").map_or("", |(_, a)| a);
        after
            .split(['(', '<'])
            .next()
            .unwrap_or_default()
            .to_owned()
    } else if let Some(quoted) = line.split(['"', '\'']).nth(1) {
        quoted.to_owned()
    } else {
        let first = line.split([':', ' ', '=']).next();
        first.unwrap_or_default().to_owned()
    };
    if test.code.is_empty() {
        code_of(&test.file, module).clone_into(&mut test.code);
    }
    let file = stem(&test.file);
    if let Some(number) = file.strip_prefix('j').and_then(|f| f.split('_').next())
        && let Ok(number) = number.parse::<u32>()
    {
        test.scenarios.push(format!("J-{number:02}"));
    }
    let mut folder = test.file.as_str();
    while let Some((up, _)) = folder.rsplit_once('/') {
        folder = up;
        if let Some(manifest) = tree.files.get(&format!("{folder}/Cargo.toml")) {
            let name = manifest.lines().find(|l| l.starts_with("name"));
            let name = name.and_then(|l| l.split('"').nth(1));
            name.unwrap_or_default().clone_into(&mut test.package);
            break;
        }
    }
}

/// The verification code that follows from the file or module of a test.
fn code_of(path: &str, module: &str) -> &'static str {
    let file = stem(path);
    let starts = |p: &str| file.starts_with(p);
    if path.contains("/test/e2e/accessibility/") {
        "A"
    } else if path.contains("/test/e2e/") {
        "E"
    } else if starts("security_") || starts("breach_") || path.contains("/test/security/") {
        "S"
    } else if starts("fault_") || path.contains("/test/fault/") {
        "F"
    } else if starts("model_") || path.contains("/test/model/") {
        "M"
    } else if starts("db_") {
        "I"
    } else if starts("conformance_") {
        "C"
    } else if path.contains("/benches/") || path.contains("/test/load/") {
        "L"
    } else if matches!(module, "prop" | "proof") || matches!(file, "prop" | "proof") {
        "P"
    } else {
        "U"
    }
}
