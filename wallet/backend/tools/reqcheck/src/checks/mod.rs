// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks of the testing document, one file for each group.

mod breach;
mod calls;
mod code;
mod gate;
mod layout;
mod links;
mod movement;
mod names;
mod numbers;
mod pages;
mod plan;
mod rights;
mod rows;
mod sides;
mod standards;
mod table_of;
mod words;

use crate::docs::Documents;
use crate::evidence::Evidence;
use crate::tree::Tree;

/// One fault, with the place and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    /// File from the root of the repository.
    pub file: String,
    /// Line, or 0 for the whole file.
    pub line: usize,
    /// Number of the check.
    pub check: &'static str,
    /// The ID or name concerned.
    pub id: String,
    /// What to do.
    pub reason: String,
}

impl Finding {
    /// A finding of `check` at a place.
    #[must_use]
    pub fn new(check: &'static str, file: &str, line: usize, id: &str, reason: &str) -> Self {
        Self {
            file: file.to_owned(),
            line,
            check,
            id: id.to_owned(),
            reason: reason.to_owned(),
        }
    }
}

/// The numbers that the build plan states and that differ from the counted ones.
#[must_use]
pub fn plan_numbers(tree: &Tree, docs: &Documents, plan: &crate::plan::Plan) -> Vec<Finding> {
    let mut found = Vec::new();
    numbers::check(tree, docs, plan, &mut found);
    found.sort();
    found
}

/// Runs every check and returns the findings sorted by file and line.
///
/// With `strict`, a row that is not `DONE` or `WITHDRAWN` and a scenario without a test
/// are findings too.
#[must_use]
pub fn run(tree: &Tree, docs: &Documents, evidence: &Evidence, strict: bool) -> Vec<Finding> {
    let mut found = docs.unreadable.clone();
    rows::check(docs, &mut found);
    names::check(tree, docs, &mut found);
    code::check(tree, docs, &mut found);
    links::check(tree, &mut found);
    layout::check(tree, &mut found);
    words::check(tree, &mut found);
    gate::check(docs, evidence, strict, &mut found);
    let plan = crate::plan::read(tree);
    sides::check(tree, docs, &plan, &mut found);
    plan::check(tree, docs, &plan, &mut found);
    numbers::check(tree, docs, &plan, &mut found);
    standards::check(tree, docs, strict, &mut found);
    breach::check(tree, evidence, strict, &mut found);
    movement::check(tree, docs, strict, &mut found);
    let rights = rights::Rights::read(tree);
    rights::check(tree, docs, &rights, &mut found);
    pages::check(tree, &rights, &mut found);
    calls::check(tree, &mut found);
    found.sort();
    found.dedup();
    found
}
