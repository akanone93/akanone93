// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sample trees for the tests.

use reqcheck::checks::{self, Finding};
use reqcheck::docs::Documents;
use reqcheck::evidence::Evidence;
use reqcheck::tree::Tree;

const MAP: &str = "| Module | Prefix | Package and schema |\n|---|---|---|\n\
    | [ledger](modules/ledger.md) | `LED` | `ledger` |\n";

/// A tree of a module map and the given files.
pub(crate) fn tree(files: &[(&str, &str)]) -> Tree {
    let mut tree = Tree::default();
    tree.files
        .insert("wallet/docs/module-map.md".into(), MAP.into());
    for (path, text) in files {
        tree.files.insert((*path).into(), (*text).into());
    }
    tree
}

/// A requirement table with one row.
pub(crate) fn row(id: &str, codes: &str, risk: &str, status: &str) -> String {
    format!(
        "| ID | Requirement | Verify | Risk | Status |\n|---|---|---|---|---|\n\
         | `{id}` | The ledger **MUST** hold. | {codes} | {risk} | {status} |\n"
    )
}

/// The findings of one tree with results of the given commit, judged at commit `now`.
pub(crate) fn judge(tree: &Tree, results: &str, strict: bool) -> Vec<Finding> {
    let results = [("r.xml".to_owned(), results.to_owned())];
    let evidence = Evidence::read(tree, &results, Some("now")).unwrap();
    checks::run(tree, &Documents::read(tree), &evidence, strict)
}

/// Whether there is a finding of this check for this ID.
pub(crate) fn has(found: &[Finding], check: &str, id: &str) -> bool {
    found.iter().any(|f| f.check == check && f.id == id)
}
