// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the tests name, how the run ended and what was reviewed.

mod junit;
mod review;
mod source;

use std::collections::BTreeSet;

use crate::tree::Tree;

pub use junit::{Case, Outcome};
pub use source::TestRef;

/// A result or record that cannot be read.
#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable(pub String);

/// The file `breach.json` of the results of a commit; none if there is none.
fn measurements(tree: &Tree, commit: &str) -> Result<Option<Vec<serde_json::Value>>, Unreadable> {
    let path = format!("wallet/test/results/{commit}/breach.json");
    tree.text(&path)
        .map(|text| serde_json::from_str(&text).map_err(|_| Unreadable(path.clone())))
        .transpose()
}

/// The proof of one run.
#[derive(Debug, Default)]
pub struct Evidence {
    /// Tests of the sources that name an ID.
    pub tests: Vec<TestRef>,
    /// Test cases of the results of this commit.
    pub cases: Vec<Case>,
    /// Requirement IDs with an accepted review record.
    pub reviews: BTreeSet<String>,
    /// Measurements of the intruders of this commit, if there are any.
    pub breach: Option<Vec<serde_json::Value>>,
}

impl Evidence {
    /// Reads tests and review records of the tree and the given result files.
    ///
    /// Results that do not carry `commit` are dropped, as are all without a commit.
    ///
    /// # Errors
    /// Refuses a result file or review record that cannot be read.
    pub fn read(
        tree: &Tree,
        results: &[(String, String)],
        commit: Option<&str>,
    ) -> Result<Self, Unreadable> {
        let mut evidence = Self {
            tests: source::tests(tree),
            cases: Vec::new(),
            reviews: review::accepted(tree)?,
            breach: commit.map(|c| measurements(tree, c)).transpose()?.flatten(),
        };
        for (path, xml) in results {
            let report = junit::parse(xml).ok_or_else(|| Unreadable(path.clone()))?;
            if commit.is_some() && report.commit.as_deref() == commit {
                evidence.cases.extend(report.cases);
            }
        }
        Ok(evidence)
    }

    /// How the test ended; none if the results do not hold it.
    #[must_use]
    pub fn outcome(&self, test: &TestRef) -> Option<Outcome> {
        if test.ignored {
            return Some(Outcome::Skipped);
        }
        self.cases
            .iter()
            .filter(|c| test.ran_as(c))
            .map(|c| c.outcome)
            .max()
    }

    /// Whether an accepted review record names the requirement.
    #[must_use]
    pub fn reviewed(&self, id: &str) -> bool {
        self.reviews.contains(id)
    }
}
