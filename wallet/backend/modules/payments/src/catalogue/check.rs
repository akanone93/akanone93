// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a biller must look like before it is taken into the catalogue (PMT-003). The same
//! check counts for a list of a supplier and for a document of the institution.

use std::collections::BTreeSet;

use crate::module::Reading;
use crate::ports::ImportedBiller;
use crate::text::plain;
use crate::{
    PaymentBillerField, PaymentBillerSource, PaymentCheckRule, PaymentFieldType, PaymentKind,
    PaymentText,
};

fn is_code(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// Names in one or more languages; `required` are those that must be there.
pub(crate) fn texts(texts: &[PaymentText], required: &[String]) -> Result<(), &'static str> {
    let mut seen = BTreeSet::new();
    for text in texts {
        if !seen.insert(text.language.as_str()) || !plain(text.text.reveal_for(&Reading), 80) {
            return Err("text");
        }
    }
    let complete = required.iter().all(|l| seen.contains(l.as_str()));
    (complete && !seen.is_empty())
        .then_some(())
        .ok_or("language")
}

fn field(field: &PaymentBillerField, required: &[String]) -> Result<(), &'static str> {
    texts(&field.labels, required)?;
    let length = 1..=64;
    if !length.contains(&field.min_length)
        || !length.contains(&field.max_length)
        || field.min_length > field.max_length
    {
        return Err("length");
    }
    let digits = matches!(
        field.r#type,
        PaymentFieldType::Digits | PaymentFieldType::Text
    );
    let fits = match field.check_rule {
        PaymentCheckRule::None => true,
        PaymentCheckRule::Luhn | PaymentCheckRule::Mod97 | PaymentCheckRule::Mod11 => digits,
        PaymentCheckRule::Prefix => field.prefix.is_some(),
        PaymentCheckRule::Choices => !field.choices.is_empty(),
    };
    let choices = field.r#type != PaymentFieldType::Choice
        || (field.check_rule == PaymentCheckRule::Choices && field.choices.len() <= 100);
    (fits && choices).then_some(()).ok_or("check_rule")
}

fn amounts(biller: &ImportedBiller) -> Result<(), &'static str> {
    let rule = &biller.shown.amount_rule;
    let fits = |money: Option<kit_money::Money>| {
        money.is_none_or(|m| m.currency() == biller.currency && m.minor_units() > 0)
    };
    let ordered = rule
        .minimum
        .zip(rule.maximum)
        .is_none_or(|(low, high)| low.minor_units() <= high.minor_units());
    (fits(rule.minimum) && fits(rule.maximum) && ordered)
        .then_some(())
        .ok_or("amount_rule")
}

/// The first fault of a biller. A document of the institution has every configured language;
/// a list of a supplier has at least one.
///
/// # Errors
/// The word of the field that is wrong.
pub fn check_biller(
    biller: &ImportedBiller,
    source: PaymentBillerSource,
    languages: &[String],
) -> Result<(), &'static str> {
    let shown = &biller.shown;
    let required = match source {
        PaymentBillerSource::Institution => languages,
        PaymentBillerSource::Connector => &[],
    };
    if !is_code(&biller.external_code) {
        return Err("external_code");
    }
    if biller.fee_rule_ref.as_deref().is_some_and(|c| !is_code(c)) {
        return Err("fee_rule_ref");
    }
    texts(&shown.names, required)?;
    let ussd = shown.ussd_code.as_ref().map(kit_contract::Code::as_str);
    let digits = |c: &str| c.len() <= 6 && c.bytes().all(|b| b.is_ascii_digit());
    if ussd.is_some_and(|c| !digits(c)) {
        return Err("ussd_code");
    }
    let hours = shown.opening_hours.as_ref();
    if hours.is_some_and(|h| !plain(h.reveal_for(&Reading), 100)) {
        return Err("opening_hours");
    }
    if shown.kind == PaymentKind::Merchant {
        return Err("kind");
    }
    amounts(biller)?;
    let mut keys = BTreeSet::new();
    if shown.fields.len() > 20 || !shown.fields.iter().all(|f| keys.insert(f.key.as_str())) {
        return Err("fields");
    }
    shown.fields.iter().try_for_each(|f| field(f, required))?;
    let identified = shown.fields.iter().any(|f| f.identifies);
    let referred = matches!(shown.kind, PaymentKind::Bill | PaymentKind::Prepaid);
    (identified || !referred).then_some(()).ok_or("identifies")
}
