// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! No floating point in the crates that handle money (`ARC-050`).
//!
//! Clippy refuses the operators and the types where they are named. It is silent about a literal
//! on which a method is called and about a text that becomes such a number, so the source text is
//! searched too. A function of a library that gives such a number without saying so in its name is
//! not seen here.

use super::rust_tokens::{Token, tokens};

/// Folders below `wallet/` with the crates that handle money.
const CRATES: [&str; 4] = [
    "backend/kit/money/",
    "backend/modules/",
    "guard/",
    "proofs/",
];

/// Names of floating-point types, also as the end of a literal or a part of the name of a function
/// such as `as_secs_f64`.
const TYPES: [&str; 4] = ["f16", "f32", "f64", "f128"];

/// Other names of the same types.
const ALIASES: [&str; 2] = ["c_float", "c_double"];

/// One permitted use of floating point. It covers one word or literal in one file.
#[derive(Debug, Clone, Copy)]
pub struct Permitted {
    /// The file, relative to `wallet/`.
    pub path: &'static str,
    /// The word or literal, as the finding names it.
    pub code: &'static str,
    /// Why no amount, rate or percentage can come from it.
    pub reason: &'static str,
}

/// The permitted uses. An entry that covers nothing, or gives no reason, is a finding too.
pub const PERMITTED: [Permitted; 0] = [];

/// Findings for all Rust files, given with paths relative to `wallet/`: each floating-point type
/// and literal in a crate that handles money, also in its tests, and each entry of `permitted`
/// that is not needed (`ARC-050`).
#[must_use]
pub fn float_findings(files: &[(String, String)], permitted: &[Permitted]) -> Vec<String> {
    let mut findings = Vec::new();
    let mut used = Vec::new();
    for (path, text) in files {
        if !CRATES.iter().any(|folder| path.starts_with(folder)) {
            continue;
        }
        for (line, code) in floats(text) {
            let entry = permitted
                .iter()
                .position(|p| p.path == path && p.code == code);
            match entry {
                Some(entry) => used.push(entry),
                None => findings.push(format!(
                    "wallet/{path}:{line}: `{code}` is floating point in a crate that handles money"
                )),
            }
        }
    }
    let idle = permitted
        .iter()
        .enumerate()
        .filter(|(place, entry)| !used.contains(place) || entry.reason.trim().is_empty())
        .map(|(_, entry)| {
            let (path, code) = (entry.path, entry.code);
            format!("wallet/{path}: the permitted `{code}` is not used or has no reason")
        });
    findings.extend(idle);
    findings
}

/// Every floating-point type and literal of a source text, with its line.
fn floats(source: &str) -> Vec<(usize, String)> {
    let tokens = tokens(source);
    let mut found = Vec::new();
    let mut rest = tokens.as_slice();
    // How many points stand directly before the next token. After exactly one comes a field.
    let mut points = 0_usize;
    while let [(line, token), after @ ..] = rest {
        if let Token::Word(word) = token {
            let code = if !word.starts_with(|c: char| c.is_ascii_digit()) {
                names_type(word).then(|| word.clone())
            } else if points == 1 {
                None
            } else {
                literal(word, after)
            };
            found.extend(code.map(|code| (*line, code)));
        }
        points = match token {
            Token::Sign('.') => points.saturating_add(1),
            _ => 0,
        };
        rest = after;
    }
    found
}

/// Whether a name is or contains the name of a type, for example `f64` or `as_secs_f64`.
fn names_type(name: &str) -> bool {
    ALIASES.contains(&name) || name.split('_').any(|part| TYPES.contains(&part))
}

/// The floating-point literal that begins with this number, if it is one: digits with an exponent
/// or the name of a type, or digits and a point that is neither part of a range nor followed by a
/// name. In a hexadecimal number the same signs are digits.
fn literal(number: &str, after: &[(usize, Token)]) -> Option<String> {
    let end = number.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_');
    if end.starts_with(['e', 'E']) || TYPES.contains(&end) {
        return Some(number.to_owned());
    }
    if !end.is_empty() {
        return None;
    }
    let mut next = after.iter().map(|(_, token)| token);
    if next.next() != Some(&Token::Sign('.')) {
        return None;
    }
    match next.next() {
        Some(Token::Word(decimals)) if decimals.starts_with(|c: char| c.is_ascii_digit()) => {
            Some(format!("{number}.{decimals}"))
        }
        Some(Token::Word(_)) => None,
        Some(Token::Sign('.')) if next.next() != Some(&Token::Sign('.')) => None,
        _ => Some(format!("{number}.")),
    }
}
