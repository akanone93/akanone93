// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-16: words that the glossary excludes do not occur.

use super::Finding;
use crate::docs::DOCS;
use crate::docs::table::prose;
use crate::tree::Tree;
use crate::tree::has_extension;

/// The excluded words that are wrong in every meaning, with what to say instead.
const EXCLUDED: [(&str, &str); 4] = [
    ("e-money account", "say wallet"),
    ("tenant", "say institution or cell"),
    ("blacklist", "say block list"),
    ("admin", "name the role"),
];

pub(super) fn check(tree: &Tree, found: &mut Vec<Finding>) {
    for (path, text) in &tree.files {
        let judged = path.starts_with(DOCS) && has_extension(path, "md");
        if !judged || path.ends_with("/glossary.md") {
            continue;
        }
        for (line, content) in prose(text) {
            let plain = content.split('`').step_by(2).collect::<Vec<_>>().join(" ");
            let plain = plain.to_lowercase();
            for (word, instead) in EXCLUDED {
                if occurs(&plain, word) {
                    found.push(Finding::new("RC-16", path, line, word, instead));
                }
            }
        }
    }
}

/// Whether the word, or its plural, stands alone in the text.
fn occurs(text: &str, word: &str) -> bool {
    let inside = |c: char| c.is_alphanumeric() || c == '_' || c == '/';
    text.match_indices(word).any(|(at, _)| {
        let before = text.get(..at).and_then(|t| t.chars().next_back());
        let after = text
            .get(at.saturating_add(word.len())..)
            .unwrap_or_default();
        let after = after.strip_prefix('s').unwrap_or(after).chars().next();
        !before.is_some_and(inside) && !after.is_some_and(inside)
    })
}
