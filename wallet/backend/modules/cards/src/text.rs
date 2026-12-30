// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Card numbers are refused wherever they come in (`CRD-001`); names for the card (`CRD-011`).

use serde_json::Value;

/// Whether any text of a request holds what looks like a card number.
pub(crate) fn holds_card_number(value: &Value) -> bool {
    match value {
        Value::String(text) => !is_identifier(text) && in_text(text),
        Value::Array(items) => items.iter().any(holds_card_number),
        Value::Object(fields) => fields.values().any(holds_card_number),
        Value::Number(number) => in_text(&number.to_string()),
        Value::Null | Value::Bool(_) => false,
    }
}

/// An entity ID or a UUID as this system writes them; nothing else is exempt.
fn is_identifier(text: &str) -> bool {
    let entity = text.split_once('_').is_some_and(|(prefix, body)| {
        ["crd", "pty", "wal", "acc", "mov"].contains(&prefix)
            && body.len() == 26
            && body
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            && body.starts_with('0')
            && body.bytes().any(|b| b.is_ascii_lowercase())
    });
    let uuid = text.len() == 36
        && text.char_indices().all(|(at, c)| match at {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        });
    entity || uuid
}

/// The value of a digit of the scripts in which a number could be written.
fn digit(c: char) -> Option<u32> {
    let code = u32::from(c);
    [0x30, 0x0660, 0x06F0, 0xFF10]
        .iter()
        .find_map(|zero| code.checked_sub(*zero).filter(|value| *value < 10))
}

/// Runs of digits, with or without spaces and hyphens between them.
fn in_text(text: &str) -> bool {
    let mut run: Vec<u32> = Vec::new();
    for c in text.chars().chain(['.']) {
        if let Some(value) = digit(c) {
            run.push(value);
        } else if !(c.is_whitespace() || c == '-') {
            if looks_like_card(&run) {
                return true;
            }
            run.clear();
        }
    }
    false
}

/// 13 to 19 digits with a valid check digit. A longer run has no use here and is refused too.
fn looks_like_card(run: &[u32]) -> bool {
    match run.len() {
        0..=12 => false,
        13..=19 => {
            let sum: u32 = run.iter().rev().enumerate().fold(0, |sum, (at, value)| {
                let value = if at % 2 == 1 {
                    value.saturating_mul(2)
                } else {
                    *value
                };
                let value = if value > 9 {
                    value.saturating_sub(9)
                } else {
                    value
                };
                sum.saturating_add(value)
            });
            sum.is_multiple_of(10)
        }
        _ => true,
    }
}

/// The longest name on a card.
const NAME_LENGTH: usize = 21;

fn printable(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_LENGTH
        && name
            .chars()
            .all(|c| c.is_ascii_alphabetic() || " -'.".contains(c))
}

/// The permitted forms of a verified name, each with its code. None where it is not Latin.
pub(crate) fn name_forms(name: &str) -> Vec<(&'static str, String)> {
    let words: Vec<&str> = name.split_whitespace().collect();
    let (Some(first), Some(last)) = (words.first(), words.last()) else {
        return Vec::new();
    };
    let initial = first.chars().next().unwrap_or(' ');
    let several = words.len() > 1;
    let mut forms = vec![("full", words.join(" "))];
    if words.len() > 2 {
        forms.push(("first_last", format!("{first} {last}")));
    }
    if several {
        forms.push(("initial_last", format!("{initial}. {last}")));
    }
    forms.retain(|(_, text)| printable(text));
    if forms.is_empty() {
        let cut: String = words.join(" ").chars().take(NAME_LENGTH).collect();
        let cut = cut.trim_end().to_owned();
        if printable(&cut) {
            forms.push(("cut", cut));
        }
    }
    forms
}

#[cfg(test)]
mod tests {
    use super::{in_text, is_identifier, name_forms};

    // Verifies: CRD-001.
    #[test]
    fn card_numbers_are_seen_in_every_writing() {
        for text in [
            "4111111111111111",
            "my card 4111 1111 1111 1111.",
            "4111-1111-1111-1111",
            "x378282246310005y",
            "4222222222222",
            "６２０００００００００００００００５",
            "123456789012345678901234567890",
        ] {
            assert!(in_text(text), "{text}");
        }
        for text in [
            "4111111111111112",
            "411111111111",
            "2026-12-01T09:15:04.120Z",
            "1234.5678",
        ] {
            assert!(!in_text(text), "{text}");
        }
        assert!(is_identifier("crd_01m8qedc00e008000000000001"));
        assert!(!is_identifier("crd_00000000004111111111111111"));
        assert!(!is_identifier("crd_4111111111111111aaaaaaaaaa"));
    }

    // Verifies: CRD-011.
    #[test]
    fn a_name_has_only_its_permitted_forms() {
        let first = name_forms("Ada Example").into_iter().next();
        assert_eq!(first, Some(("full", "Ada Example".to_owned())));
        let long = name_forms("Maximiliana Theodora Longname");
        let codes: Vec<&str> = long.iter().map(|(code, _)| *code).collect();
        assert_eq!(codes, ["first_last", "initial_last"]);
        assert_eq!(name_forms("Ада Пример").len(), 0);
        let cut = name_forms(&"a".repeat(30)).into_iter().next();
        assert_eq!(cut.map(|(_, name)| name.len()), Some(21));
    }
}
