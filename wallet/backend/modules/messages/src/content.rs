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
    /// The value names the person the message goes to.
    pub(crate) own: bool,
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

/// Languages that write a decimal comma and the day first.
fn comma(language: &str) -> bool {
    let primary = language.split('-').next().unwrap_or(language);
    ["de", "es", "fr", "it", "pt"].contains(&primary)
}

fn money(amount: Money, language: &str) -> String {
    let mut number = amount.to_decimal_text();
    if comma(language) {
        number = number.replace('.', ",");
    }
    format!("{} {number}", amount.currency().code())
}

fn date(date: &str, language: &str) -> String {
    let mut parts = date.split('-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(year), Some(month), Some(day)) if comma(language) => format!("{day}/{month}/{year}"),
        _ => date.to_owned(),
    }
}

/// The value of one placeholder of the rule; nothing if it is missing, twice there, of
/// another type or harmful. `party` gives the name of the party of a value.
pub(crate) fn filled(
    name: &str,
    kind: Kind,
    values: &[MessageValue],
    party: Option<&str>,
    language: &str,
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
        Kind::Money => money(value.money?, language),
        Kind::Date => date(&value.date?.to_string(), language),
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
        own: false,
    })
}

/// Whether a value may stand in a text of this channel. `detail` is the choice of the person
/// to see amounts on the locked screen. An email holds no more of a person than the own name.
pub(crate) fn may_show(channel: MessageChannel, value: &Filled, detail: bool) -> bool {
    match channel {
        MessageChannel::Push => {
            detail
                || !matches!(
                    value.kind,
                    Kind::Money | Kind::MaskedAccount | Kind::PartyName
                )
        }
        MessageChannel::Email => match value.kind {
            Kind::Date => true,
            Kind::PartyName => value.own,
            _ => false,
        },
        _ => true,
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
pub(crate) fn render(
    template: &str,
    channel: MessageChannel,
    values: &[Filled],
    detail: bool,
) -> Option<String> {
    names(template)?;
    let mut parts = template.split('{');
    let mut text = parts.next()?.to_owned();
    for part in parts {
        let (name, rest) = part.split_once('}')?;
        let value = values.iter().find(|value| value.name == name)?;
        if !may_show(channel, value, detail) {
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

const SECRETS: [&str; 6] = ["pin", "password", "passcode", "code", "otp", "secret"];
const ASKS: [&str; 12] = [
    "send", "reply", "enter", "give", "tell", "share", "confirm", "type", "call", "provide",
    "submit", "forward",
];

/// Whether a sentence asks the person for a PIN, password or code.
fn asks_for_secret(sentence: &str) -> bool {
    let words: Vec<&str> = sentence
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .collect();
    let secret = words.iter().any(|word| SECRETS.contains(word));
    let negated = |before: &[&str]| {
        before
            .iter()
            .rev()
            .take(2)
            .any(|word| ["never", "not", "don't", "nobody"].contains(word))
    };
    secret
        && words
            .iter()
            .enumerate()
            .any(|(at, word)| ASKS.contains(word) && !words.get(..at).is_some_and(negated))
}

/// A template that holds no link in an SMS and asks for no secret anywhere.
pub(crate) fn safe_template(channel: MessageChannel, template: &str) -> bool {
    let lower = template.to_lowercase();
    let link = ["://", "www.", "mailto:", "tel:"]
        .iter()
        .any(|mark| lower.contains(mark))
        || lower.split_whitespace().any(domain);
    let sms = matches!(channel, MessageChannel::Sms | MessageChannel::Voice);
    (!sms || !link) && !lower.split(['.', '!', '?', ';', '\n']).any(asks_for_secret)
}

/// The characters of GSM 03.38; those of the extension table count twice.
const GSM: &str = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?¡\
    ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà";

/// The number of SMS parts of a text: GSM-7 160 in one and 153 each of several, UCS-2 70 and 67.
pub(crate) fn sms_parts(text: &str) -> u32 {
    let gsm: Option<usize> = text
        .chars()
        .map(|c| match c {
            '^' | '{' | '}' | '\\' | '[' | '~' | ']' | '|' | '€' => Some(2),
            _ => GSM.contains(c).then_some(1),
        })
        .sum();
    let (length, one, each) = match gsm {
        Some(length) => (length, 160, 153_usize),
        None => (text.encode_utf16().count(), 70, 67),
    };
    let parts = if length <= one {
        1
    } else {
        length.div_ceil(each)
    };
    u32::try_from(parts).unwrap_or(u32::MAX)
}

/// Bytes as lower case hex.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}
