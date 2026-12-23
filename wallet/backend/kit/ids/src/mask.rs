// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Masked values, computed on the server. A masked value cannot be turned back.

use std::fmt;

use crate::IdError;

const DOT: char = '•';

/// Country calling codes of two digits; 1 and 7 have one, all others three.
const TWO_DIGIT_CODES: &str = "20 27 30 31 32 33 34 36 39 40 41 43 44 45 46 47 48 49 51 52 53 54 \
                               55 56 57 58 60 61 62 63 64 65 66 81 82 84 86 90 91 92 93 94 95 98";

/// A value from which the hidden part is gone. Safe to send where the full value is not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Masked(String);

impl fmt::Display for Masked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Masks an E.164 number as `+251 91• ••• •34`: the calling code, at most two leading and
/// two final digits of the rest, and never more than half of the rest.
///
/// # Errors
/// `Malformed` for a text that is not `+` and 8 to 15 digits, the first not 0.
pub fn mask_phone(e164: &str) -> Result<Masked, IdError> {
    let digits = e164.strip_prefix('+').ok_or(IdError::Malformed)?;
    if !(8..=15).contains(&digits.len())
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || digits.starts_with('0')
    {
        return Err(IdError::Malformed);
    }
    let code_len = if digits.starts_with(['1', '7']) {
        1
    } else if digits
        .get(..2)
        .is_some_and(|two| TWO_DIGIT_CODES.split(' ').any(|code| code == two))
    {
        2
    } else {
        3
    };
    let (code, national) = digits
        .split_at_checked(code_len)
        .ok_or(IdError::Malformed)?;
    Ok(Masked(format!("+{code} {}", mask_national(national))))
}

fn mask_national(national: &str) -> String {
    let length = national.len();
    let shown = (length / 4).min(2);
    let hidden = shown..length.saturating_sub(shown);
    let mut text = String::new();
    for (place, digit) in national.chars().enumerate() {
        // Groups of three; a single last digit stays with the group before it.
        if place > 0 && place % 3 == 0 && length.saturating_sub(place) > 1 {
            text.push(' ');
        }
        text.push(if hidden.contains(&place) { DOT } else { digit });
    }
    text
}

/// Masks an account number as `•••• 4821`. Of a number shorter than eight characters nothing
/// is shown.
///
/// # Errors
/// `Malformed` for an empty text or a character other than ASCII letters, digits, space and
/// hyphen.
pub fn mask_account(number: &str) -> Result<Masked, IdError> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == ' ' || c == '-';
    if !number.chars().all(allowed) {
        return Err(IdError::Malformed);
    }
    let compact: String = number.chars().filter(char::is_ascii_alphanumeric).collect();
    if compact.is_empty() {
        return Err(IdError::Malformed);
    }
    let end = compact
        .len()
        .checked_sub(4)
        .filter(|start| *start >= 4)
        .and_then(|start| compact.get(start..));
    Ok(Masked(end.map_or_else(
        || "••••".to_owned(),
        |end| format!("•••• {end}"),
    )))
}

/// Masks a card as `•••• 4821` from its last four digits. It takes nothing longer, so that a
/// full card number never enters.
///
/// # Errors
/// `Malformed` for anything but four digits.
pub fn mask_card(last_four: &str) -> Result<Masked, IdError> {
    if last_four.len() != 4 || !last_four.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(IdError::Malformed);
    }
    Ok(Masked(format!("•••• {last_four}")))
}

/// Characters that are not seen but can take the place of others or change how they are shown: the
/// default ignorable ones of Unicode, and control characters.
fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}' | '\u{1160}'
            | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFF8}'
            | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}')
}

/// Masks a name as `Al• Be•`: of each part at most two characters and never the whole part.
/// No part is taken to be a family name.
///
/// # Errors
/// `Malformed` for a name without a visible character.
pub fn mask_name(name: &str) -> Result<Masked, IdError> {
    let parts: Vec<String> = name
        .split_whitespace()
        .filter_map(|part| {
            let seen: Vec<char> = part.chars().filter(|c| !invisible(*c)).collect();
            let shown = seen.len().checked_sub(1)?.min(2);
            Some(seen.into_iter().take(shown).chain([DOT]).collect())
        })
        .collect();
    if parts.is_empty() {
        return Err(IdError::Malformed);
    }
    Ok(Masked(parts.join(" ")))
}
