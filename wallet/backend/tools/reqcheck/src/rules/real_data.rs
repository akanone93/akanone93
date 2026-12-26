// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `VER-021`: a phone number or e-mail address in program text that could belong to a real
//! person. Allowed are the numbers of the generator (`+999`), the ranges that are kept for
//! fiction, and the domains that are reserved for examples.

use super::{is_own, is_source};
use crate::checks::Finding;
use crate::tree::{Tree, has_extension};

const RULE: &str = "VER-021";
const DOMAINS: [&str; 3] = ["example.com", "example.net", "example.org"];
const ENDINGS: [&str; 4] = [".example", ".test", ".invalid", ".localhost"];

/// Whether a number, as digits after the `+`, is of a range that no person holds.
fn reserved_number(digits: &str) -> bool {
    // +999 is the test country; +1 NXX 555 01XX and +44 7700 900XXX are kept for fiction.
    digits.starts_with("999")
        || (digits.len() == 11 && digits.starts_with('1') && digits.get(4..9) == Some("55501"))
        || (digits.len() == 12 && digits.starts_with("447700900"))
}

/// The international numbers of a line that are not reserved.
fn numbers(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut before = ' ';
    for (at, c) in line.char_indices() {
        if c == '+' && !before.is_alphanumeric() {
            let rest = line.get(at.saturating_add(1)..).unwrap_or_default();
            let digits: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || " -()".contains(*c))
                .filter(char::is_ascii_digit)
                .collect();
            let direct = rest.starts_with(|c: char| c.is_ascii_digit() && c != '0');
            if direct && (8..=15).contains(&digits.len()) && !reserved_number(&digits) {
                found.push(format!("+{digits}"));
            }
        }
        before = c;
    }
    found
}

/// The e-mail addresses of a line whose domain is not reserved.
fn addresses(line: &str) -> Vec<String> {
    let local = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
    let domain = |c: char| c.is_ascii_alphanumeric() || ".-".contains(c);
    let mut found = Vec::new();
    for (at, _) in line.match_indices('@') {
        let head = line.get(..at).unwrap_or_default();
        let user = head.trim_end_matches(local);
        let user = head.get(user.len()..).unwrap_or_default();
        let tail = line.get(at.saturating_add(1)..).unwrap_or_default();
        let host: String = tail.chars().take_while(|c| domain(*c)).collect();
        let host = host.trim_end_matches(['.', '-']).to_ascii_lowercase();
        let top = host.rsplit_once('.').map_or("", |(_, t)| t);
        let real = !user.is_empty()
            && top.len() >= 2
            && top.chars().all(|c| c.is_ascii_alphabetic())
            && !ENDINGS.iter().any(|e| host.ends_with(e))
            && !DOMAINS
                .iter()
                .any(|d| host == *d || host.ends_with(&format!(".{d}")));
        if real {
            found.push(format!("{user}@{host}"));
        }
    }
    found
}

/// Every value of the program text that looks real, with its key `file value` for the list.
#[must_use]
pub fn findings(tree: &Tree) -> Vec<(String, Finding)> {
    let mut found = std::collections::BTreeMap::new();
    for (path, text) in &tree.files {
        if is_own(path) || !(is_source(path) || has_extension(path, "json")) {
            continue;
        }
        for (number, line) in (1_usize..).zip(text.lines()) {
            for value in numbers(line).into_iter().chain(addresses(line)) {
                let reason = "use data of the generator or of a reserved range";
                found
                    .entry(format!("{path} {value}"))
                    .or_insert_with(|| Finding::new(RULE, path, number, &value, reason));
            }
        }
    }
    found.into_iter().collect()
}
