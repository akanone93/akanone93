// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The notes of the steps under `wallet/notes/`.

use crate::tree::Tree;

const NOTES: &str = "wallet/notes/";

/// One note.
#[derive(Debug, Default, Clone)]
pub struct Note {
    /// Path of the note.
    pub file: String,
    /// Whole text.
    pub text: String,
    /// Numbers of the steps that the note covers.
    pub steps: Vec<String>,
    /// Value of the field `State`.
    pub state: String,
    /// Value of the field `Side`.
    pub side: String,
    /// Sessions that have written, without their dates.
    pub authors: Vec<String>,
    /// The reviewing session, empty when none is named.
    pub reviewer: String,
}

impl Note {
    /// Every note of the tree, without the template.
    #[must_use]
    pub fn read_all(tree: &Tree) -> Vec<Self> {
        tree.files
            .iter()
            .filter_map(|(path, text)| Self::read(path, text))
            .collect()
    }

    /// The note of this file; none if the file is no note of a step.
    #[must_use]
    pub fn read(path: &str, text: &str) -> Option<Self> {
        let name = path.strip_prefix(NOTES)?.strip_suffix(".md")?;
        if !name.starts_with('w') {
            return None;
        }
        let field = |name: &str| {
            let start = format!("| {name} |");
            let value = text.lines().find_map(|l| l.strip_prefix(&start));
            let value = value.unwrap_or_default().trim().trim_end_matches('|');
            value.trim().trim_matches('`').to_owned()
        };
        let reviewer = field("Reviewer session");
        let none = reviewer.starts_with("not ");
        Some(Self {
            file: path.to_owned(),
            text: text.to_owned(),
            steps: steps(name, text),
            state: field("State"),
            side: field("Side"),
            authors: field("Author sessions")
                .split(';')
                .map(session)
                .filter(|a| !a.is_empty())
                .collect(),
            reviewer: if none {
                String::new()
            } else {
                session(&reviewer)
            },
        })
    }
}

/// The session without the date behind the last comma.
fn session(entry: &str) -> String {
    let entry = entry.trim();
    match entry.rsplit_once(", ") {
        Some((name, date)) if date.starts_with("20") => name.to_owned(),
        _ => entry.to_owned(),
    }
}

/// The step of the file name and every other step that the title names.
fn steps(name: &str, text: &str) -> Vec<String> {
    let number = name.to_uppercase();
    let mut steps = Vec::new();
    if let Some((package, step)) = number.rsplit_once('-') {
        steps.push(format!("{package}.{}", step.to_lowercase()));
    }
    let title = text
        .lines()
        .find(|l| l.starts_with("# "))
        .unwrap_or_default();
    let named = title
        .split([' ', ',', ':'])
        .filter(|w| w.starts_with('W') && w.contains('.'));
    steps.extend(named.map(str::to_owned));
    steps.sort();
    steps.dedup();
    steps
}
