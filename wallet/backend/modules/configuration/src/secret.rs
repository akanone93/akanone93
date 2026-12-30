// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Finds secrets in a document (CFG-004). Nothing found is ever repeated.

use serde_json::Value;

const SECRET_NAMES: [&str; 8] = [
    "secret",
    "password",
    "passwd",
    "token",
    "apikey",
    "api_key",
    "privatekey",
    "private_key",
];
const MARKS: [&str; 7] = [
    "-----BEGIN",
    "sk_",
    "sk-",
    "ghp_",
    "AKIA",
    "xoxb-",
    "password=",
];

/// Whether the document holds a secret, or what looks like one. A member whose name ends in
/// `Ref` names the place of a secret and is allowed.
#[must_use]
pub(crate) fn holds_secret(value: &Value) -> bool {
    match value {
        Value::Object(members) => members.iter().any(|(name, member)| {
            (secret_name(name) && !member.is_boolean() && !member.is_object())
                || looks_secret(name)
                || holds_secret(member)
        }),
        Value::Array(items) => items.iter().any(holds_secret),
        Value::String(text) => looks_secret(text),
        _ => false,
    }
}

fn secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.ends_with("Ref") && SECRET_NAMES.iter().any(|part| lower.contains(part))
}

fn looks_secret(text: &str) -> bool {
    MARKS.iter().any(|mark| text.contains(mark))
        || text.to_ascii_lowercase().contains("bearer ")
        || (text.starts_with("eyJ") && text.matches('.').count() >= 2)
        || text
            .split(|c: char| !(c.is_ascii_alphanumeric() || "+/=_-".contains(c)))
            .any(random_run)
}

/// A long run that mixes small letters, capitals and digits, as keys do.
fn random_run(run: &str) -> bool {
    run.len() >= 32
        && run.bytes().any(|b| b.is_ascii_lowercase())
        && run.bytes().any(|b| b.is_ascii_uppercase())
        && run.bytes().any(|b| b.is_ascii_digit())
}
