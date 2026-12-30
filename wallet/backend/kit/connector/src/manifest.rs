// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a program offers (§7), and the check of a configuration document against it.

use serde_json::{Map, Value};

use crate::Places;

/// How the outcome of an unknown request is found out (§6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enquiry {
    /// An enquiry that executes nothing.
    Supported,
    /// A reversal that may be repeated until it is confirmed.
    Reversal,
    /// Only a statement or report decides.
    StatementOnly,
}

/// What an operation of the manifest promises and how its message is registered.
#[derive(Debug, Clone, Copy)]
pub struct OperationDecl {
    /// Name.
    pub name: &'static str,
    /// Whether it lets money leave.
    pub value: bool,
    /// Whether it has an effect outside and answers a repeat as before.
    pub effect: bool,
    /// Longest time of one attempt, in milliseconds.
    pub timeout_ms: u64,
    /// Time after which "not found" is proof.
    pub not_found_after_ms: u64,
    /// Time for which the external system keeps results.
    pub kept_for_ms: u64,
    /// How an unknown request is decided.
    pub enquiry: Enquiry,
    /// Highest number for a minute.
    pub per_minute: u32,
    /// Highest amount for a minute, for each currency.
    pub minute_amounts: &'static [(&'static str, u64)],
    /// Largest amount of one request, for each currency.
    pub largest_amounts: &'static [(&'static str, u64)],
    /// Where amount, currency, destination and reference stand, only with money.
    pub places: Option<Places>,
    /// Places with the only value permitted there.
    pub fixed: &'static [(&'static str, &'static str)],
    /// Places that must not occur.
    pub absent: &'static [&'static str],
}

/// A message that the external system sends by itself.
#[derive(Debug, Clone, Copy)]
pub struct Callback {
    /// Name of the type.
    pub name: &'static str,
    /// Time within which an answer is expected.
    pub answer_within_ms: Option<u64>,
}

/// What a value of a setting may be.
#[derive(Debug, Clone, Copy)]
pub enum SettingKind {
    /// Text of at most this many characters, not empty.
    Text(usize),
    /// A whole number within these bounds.
    Number(u64, u64),
    /// One of these words.
    Word(&'static [&'static str]),
}

/// One setting of the schema.
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    /// Name.
    pub name: &'static str,
    /// Its values.
    pub kind: SettingKind,
}

/// One fault of a configuration document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Where it stands.
    pub path: String,
    /// `missing`, `unknown` or `value`.
    pub code: &'static str,
}

/// What the program offers (§7).
#[derive(Debug, Clone)]
pub struct Manifest {
    /// Name of the connector.
    pub name: &'static str,
    /// Version.
    pub version: &'static str,
    /// SHA-256 of the delivered build.
    pub build_id: &'static str,
    /// Version of the contract.
    pub contract_version: &'static str,
    /// Types of the contract.
    pub types: &'static [&'static str],
    /// Whether it plays no real external system.
    pub simulator: bool,
    /// Its operations.
    pub operations: &'static [OperationDecl],
    /// External codes that are final, with the reason each suggests.
    pub refusals: &'static [(&'static str, &'static str)],
    /// External codes that ask to come later.
    pub busy: &'static [&'static str],
    /// Written guarantee that a server error means nothing was executed.
    pub server_error_means_not_executed: bool,
    /// The settings of the program; every one is required.
    pub settings: &'static [Setting],
    /// Messages that the external system sends.
    pub callbacks: &'static [Callback],
    /// Kinds of files, with whether they go out.
    pub files: &'static [(&'static str, bool)],
    /// Named features of the types.
    pub features: &'static [(&'static str, &'static str)],
    /// Characters the external system cannot carry, with what stands for them.
    pub transliteration: &'static [(char, &'static str)],
}

impl Manifest {
    /// The declaration of an operation.
    #[must_use]
    pub fn operation(&self, name: &str) -> Option<&'static OperationDecl> {
        let operations: &'static [OperationDecl] = self.operations;
        operations.iter().find(|o| o.name == name)
    }

    /// The value of a feature.
    #[must_use]
    pub fn feature(&self, name: &str) -> Option<&'static str> {
        let features: &'static [(&'static str, &'static str)] = self.features;
        features.iter().find(|f| f.0 == name).map(|f| f.1)
    }
}

fn fits(kind: SettingKind, value: &Value) -> bool {
    match kind {
        SettingKind::Text(longest) => value
            .as_str()
            .is_some_and(|t| !t.is_empty() && t.chars().count() <= longest),
        SettingKind::Number(low, high) => value.as_u64().is_some_and(|n| (low..=high).contains(&n)),
        SettingKind::Word(words) => value.as_str().is_some_and(|t| words.contains(&t)),
    }
}

/// Every fault of a document: what is missing, unknown or out of bounds.
#[must_use]
pub fn findings(settings: &[Setting], document: &Map<String, Value>) -> Vec<Finding> {
    let finding = |name: &str, code| Finding {
        path: format!("/{name}"),
        code,
    };
    let unknown = document
        .keys()
        .filter(|name| settings.iter().all(|s| s.name != name.as_str()))
        .map(|name| finding(name, "unknown"));
    let wrong = settings.iter().filter_map(|s| match document.get(s.name) {
        None => Some(finding(s.name, "missing")),
        Some(value) if !fits(s.kind, value) => Some(finding(s.name, "value")),
        Some(_) => None,
    });
    wrong.chain(unknown).collect()
}
