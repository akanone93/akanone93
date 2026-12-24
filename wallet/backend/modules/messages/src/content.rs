// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What may stand in a text. A value of an event is hostile until it is shown to be harmless:
//! no markup, link, control or direction character, and no long number.

use kit_money::Money;

use crate::ports::{Kind, Rule};
use crate::{MessageChannel, MessageValue};

const LONGEST: usize = 100;
/// Digits in a row from which a number may be a code or an account number.
const LONG_NUMBER: usize = 7;

/// A value that is ready to stand in a text. A party name is filled in by the caller.
#[derive(Clone)]
pub(crate) struct Filled {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) text: String,
}

fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// `evil.example`: a dot between a letter or digit and two or more letters.
fn domain(word: &str) -> bool {
    word.split('.')
        .zip(word.split('.').skip(1))
        .any(|(before, after)| {
            before.ends_with(char::is_alphanumeric)
                && after.chars().take_while(|c| c.is_alphabetic()).count() >= 2
        })
}

fn long_number(text: &str) -> bool {
    let mut run = 0_usize;
    text.chars().any(|c| {
        if c.is_numeric() {
            run = run.saturating_add(1);
        } else if !matches!(c, ' ' | '-' | '.' | '/') {
            run = 0;
        }
        run >= LONG_NUMBER
    })
}

/// A text from outside that is free of markup, links and hidden characters.
pub(crate) fn harmless(text: &str) -> bool {
    let lower = text.to_lowercase();
    !text.trim().is_empty()
        && text.chars().count() <= LONGEST
        && !text.chars().any(|c| hidden(c) || "<>[]{}`\\".contains(c))
        && ![
            "://",
            "www.",
            "&#",
            "mailto:",
            "javascript:",
            "tel:",
            "data:",
        ]
        .iter()
        .any(|mark| lower.contains(mark))
        && !lower.split_whitespace().any(domain)
}

/// At most four digits of the end, everything before them masked.
fn masked(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    text.chars().count() <= LONGEST
        && digits <= 4
        && text.chars().any(|c| matches!(c, '*' | '•' | 'x' | 'X'))
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || " -*•xX".contains(c))
}

fn money(amount: Money) -> String {
    format!("{} {}", amount.currency().code(), amount.to_decimal_text())
}

/// The value of one placeholder of the rule; nothing if it is missing, twice there, of
/// another type or harmful. `party` gives the name of the party of a value.
pub(crate) fn filled(
    name: &str,
    kind: Kind,
    values: &[MessageValue],
    party: Option<&str>,
) -> Option<Filled> {
    let mut found = values.iter().filter(|value| value.name.as_str() == name);
    let (value, None) = (found.next()?, found.next()) else {
        return None;
    };
    let given = [
        value.money.is_some(),
        value.date.is_some(),
        value.masked_account.is_some(),
        value.party_id.is_some(),
        value.text.is_some(),
    ];
    if given.iter().filter(|is| **is).count() != 1 {
        return None;
    }
    let secret = ["code", "pin", "password", "otp"].contains(&name);
    let text = match kind {
        Kind::Money => money(value.money?),
        Kind::Date => value.date?.to_string(),
        Kind::MaskedAccount => {
            Some(crate::seal::text(value.masked_account.as_ref()?)).filter(|text| masked(text))?
        }
        Kind::PartyName => party.filter(|name| harmless(name))?.to_owned(),
        Kind::Text => {
            let exempt = ["token", "reference", "number"].contains(&name);
            Some(crate::seal::text(value.text.as_ref()?))
                .filter(|text| harmless(text) && (exempt || !long_number(text)))?
        }
    };
    (!secret).then(|| Filled {
        name: name.to_owned(),
        kind,
        text,
    })
}

/// What must not stand on a locked screen or in an email.
fn private(channel: MessageChannel, kind: Kind) -> bool {
    match channel {
        MessageChannel::Push => {
            matches!(kind, Kind::Money | Kind::MaskedAccount | Kind::PartyName)
        }
        MessageChannel::Email => matches!(kind, Kind::Money | Kind::MaskedAccount),
        _ => false,
    }
}

/// The names of the placeholders of a template; nothing for a broken one.
pub(crate) fn names(template: &str) -> Option<Vec<&str>> {
    let mut parts = template.split('{');
    let first = parts.next()?;
    let mut found = Vec::new();
    if first.contains('}') {
        return None;
    }
    for part in parts {
        let (name, rest) = part.split_once('}')?;
        if name.is_empty() || rest.contains('}') {
            return None;
        }
        found.push(name);
    }
    Some(found)
}

/// The text with every place filled; nothing if one would stay empty or show what it must not.
pub(crate) fn render(template: &str, channel: MessageChannel, values: &[Filled]) -> Option<String> {
    names(template)?;
    let mut parts = template.split('{');
    let mut text = parts.next()?.to_owned();
    for part in parts {
        let (name, rest) = part.split_once('}')?;
        let value = values.iter().find(|value| value.name == name)?;
        if private(channel, value.kind) {
            return None;
        }
        text.push_str(&value.text);
        text.push_str(rest);
    }
    Some(text)
}

/// The kind of a placeholder of a rule.
pub(crate) fn kind_of(rule: &Rule, name: &str) -> Option<Kind> {
    let mut all = rule.placeholders.iter();
    all.find(|(known, _)| known == name).map(|(_, kind)| *kind)
}
