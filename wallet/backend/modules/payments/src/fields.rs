// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The entered values (PMT-010): type, length and check rule of each field, the reference
//! that they form, and the masked forms.

use kit_contract::Code;

use crate::module::Reading;
use crate::{
    PaymentBillerField, PaymentCheckRule, PaymentError, PaymentFieldType, PaymentFieldValue,
};

/// The values of one reference in the order of the fields of the biller.
pub(crate) struct Reference {
    /// Every value, as it is kept in the vault and sent to the biller.
    pub(crate) whole: String,
    /// The values that identify the customer, over which the hash is made.
    pub(crate) identity: String,
    /// What may be shown of them.
    pub(crate) masked: String,
}

fn digit_values(value: &str) -> Option<Vec<u32>> {
    value.chars().map(|c| c.to_digit(10)).collect()
}

fn luhn(value: &str) -> bool {
    digit_values(value).is_some_and(|digits| {
        let sum = digits.iter().rev().enumerate().fold(0_u32, |sum, (at, d)| {
            let d = if at % 2 == 1 { d.saturating_mul(2) } else { *d };
            sum.saturating_add(if d > 9 { d.saturating_sub(9) } else { d })
        });
        sum % 10 == 0
    })
}

/// ISO 7064 MOD 97-10: the number leaves 1.
fn mod97(value: &str) -> bool {
    digit_values(value).is_some_and(|digits| {
        digits.iter().fold(0_u32, |rest, d| {
            rest.saturating_mul(10).saturating_add(*d) % 97
        }) == 1
    })
}

/// Weights 2 to 7 from the right over all but the last digit, which is the check digit.
fn mod11(value: &str) -> bool {
    digit_values(value).is_some_and(|digits| {
        let Some((check, rest)) = digits.split_last() else {
            return false;
        };
        let weights = (2..=7_u32).cycle();
        let sum = rest
            .iter()
            .rev()
            .zip(weights)
            .fold(0_u32, |sum, (d, w)| sum.saturating_add(d.saturating_mul(w)));
        let wanted = 11_u32.saturating_sub(sum % 11) % 11;
        wanted == *check
    })
}

fn is_period(value: &str) -> bool {
    let (year, month) = value
        .split_once('-')
        .map_or((value, None), |(y, m)| (y, Some(m)));
    let digits = |text: &str, n| text.len() == n && text.bytes().all(|b| b.is_ascii_digit());
    digits(year, 4) && month.is_none_or(|m| digits(m, 2) && ("01"..="12").contains(&m))
}

fn fits(field: &PaymentBillerField, value: &str) -> bool {
    let choices = || field.choices.iter().any(|c| c.as_str() == value);
    let length = u32::try_from(value.chars().count()).unwrap_or(u32::MAX);
    let typed = match field.r#type {
        PaymentFieldType::Digits => value.bytes().all(|b| b.is_ascii_digit()),
        PaymentFieldType::Text => value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" /-_.".contains(&b)),
        PaymentFieldType::Period => is_period(value),
        PaymentFieldType::Choice => choices(),
    };
    let ruled = match field.check_rule {
        PaymentCheckRule::None => true,
        PaymentCheckRule::Luhn => luhn(value),
        PaymentCheckRule::Mod97 => mod97(value),
        PaymentCheckRule::Mod11 => mod11(value),
        PaymentCheckRule::Prefix => field
            .prefix
            .as_ref()
            .is_some_and(|p| value.starts_with(p.as_str())),
        PaymentCheckRule::Choices => choices(),
    };
    typed && ruled && (field.min_length..=field.max_length).contains(&length)
}

fn broken(field: Code) -> PaymentError {
    PaymentError::ReferenceFormat { field }
}

/// The last four signs behind dots; nothing of a value of four signs or fewer.
pub(crate) fn mask(value: &str) -> String {
    let length = value.chars().count();
    let shown: String = if length > 4 {
        value.chars().skip(length.saturating_sub(4)).collect()
    } else {
        String::new()
    };
    format!("•••• {shown}").trim_end().to_owned()
}

/// The first letter of each word of a name; nothing where there is none.
pub(crate) fn mask_name(name: &str) -> Option<String> {
    let words: Vec<String> = name
        .split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphabetic()))
        .take(5)
        .map(|first| format!("{first}•••"))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// The reference of the entered values: each field of the biller exactly once.
///
/// # Errors
/// `ReferenceFormat` with the first field that is missing, twice, unknown or wrong.
pub(crate) fn reference(
    fields: &[PaymentBillerField],
    values: &[PaymentFieldValue],
) -> Result<Reference, PaymentError> {
    if let Some(unknown) = values
        .iter()
        .find(|v| !fields.iter().any(|f| f.key == v.key))
    {
        return Err(broken(unknown.key.clone()));
    }
    let (mut whole, mut identity, mut shown) = (Vec::new(), Vec::new(), Vec::new());
    for field in fields {
        let mut given = values.iter().filter(|v| v.key == field.key);
        let (Some(first), None) = (given.next(), given.next()) else {
            return Err(broken(field.key.clone()));
        };
        let value = first.value.reveal_for(&Reading).as_str();
        if !fits(field, value) {
            return Err(broken(field.key.clone()));
        }
        let line = format!("{}={value}", field.key.as_str());
        if field.identifies {
            identity.push(line.clone());
            shown.push(value);
        }
        whole.push(line);
    }
    Ok(Reference {
        whole: whole.join("\n"),
        identity: identity.join("\n"),
        masked: mask(&shown.join(" ")),
    })
}

#[cfg(test)]
mod tests {
    use super::{luhn, mask, mask_name, mod11, mod97};

    // Verifies: PMT-010.
    #[test]
    fn check_digits() {
        assert!(luhn("79927398713") && !luhn("79927398710") && !luhn("7992a"));
        // 195 and 98 leave 1 when divided by 97.
        assert!(mod97("195") && mod97("98") && !mod97("196") && !mod97(""));
        // 3615: 5*2 + 1*3 + 6*4 + 3*5 = 52, 52 mod 11 = 8, the check digit is 3.
        assert!(mod11("36153") && !mod11("36155") && !mod11(""));
    }

    // Verifies: PMT-011.
    #[test]
    fn nothing_whole_is_shown() {
        assert_eq!(mask("12345678"), "•••• 5678");
        assert_eq!(mask("1234"), "••••");
        assert_eq!(mask_name("Abebe Kebede 9").unwrap(), "A••• K•••");
        assert_eq!(mask_name("  7 "), None);
    }
}
