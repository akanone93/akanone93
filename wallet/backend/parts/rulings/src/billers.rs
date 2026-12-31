// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The documents `billers`: one for each biller of the institution, named after its code
//! (`PMT-003`).

use std::collections::BTreeSet;

use configuration::checks::Documents;
use kit_contract::{Code, Language, PersonalText};
use kit_ids::BillerId;
use kit_money::{Currency, Money};
use kit_program::run::StartFault;
use payments::{
    ImportedBiller, PaymentAmountRule, PaymentAmountRuleKind, PaymentBiller, PaymentBillerField,
    PaymentBillerSource, PaymentBillerState, PaymentCheckRule, PaymentFieldType, PaymentKind,
    PaymentText, check_biller,
};
use serde_json::Value;

use crate::{amount, count, documents, each, flag, known, maybe, word};

const KIND: &str = "billers";
/// Stands for the ID that `payments` gives when it stores the biller.
const NO_ID: &str = "bil_01m8qedc00e008000000000001";

fn code(value: &Value, name: &str) -> Option<Code> {
    Code::parse(&word(value, name)?).ok()
}

fn text(value: &Value) -> Option<PaymentText> {
    Some(PaymentText {
        language: Language::parse(&word(value, "language")?).ok()?,
        text: PersonalText::new(word(value, "text")?),
    })
}

fn field(value: &Value) -> Option<PaymentBillerField> {
    let choice = |choice: &Value| Code::parse(choice.as_str()?).ok();
    Some(PaymentBillerField {
        key: code(value, "key")?,
        labels: each(value, "labels", text)?,
        r#type: known!(value, "type", PaymentFieldType),
        min_length: count(value, "minLength")?,
        max_length: count(value, "maxLength")?,
        check_rule: known!(value, "checkRule", PaymentCheckRule),
        prefix: maybe(value, "prefix", code)?,
        choices: each(value, "choices", choice)?,
        example_picture: None,
        identifies: flag(value, "identifies")?,
    })
}

fn biller(name: &str, value: &Value, languages: &[String]) -> Option<ImportedBiller> {
    let currency = Currency::parse(&word(value, "currencyCode")?).ok()?;
    let rule = value.get("amountRule")?;
    let bound = |name| {
        let minor = maybe(rule, name, amount)?;
        Some(minor.map(|minor| Money::new(currency, minor)))
    };
    let found = ImportedBiller {
        external_code: name.to_owned(),
        fee_rule_ref: maybe(value, "feeRule", word)?,
        currency,
        shown: PaymentBiller {
            biller_id: BillerId::parse(NO_ID).ok()?,
            source: PaymentBillerSource::Institution,
            kind: known!(value, "kind", PaymentKind),
            names: each(value, "names", text)?,
            category: code(value, "category")?,
            region: code(value, "region")?,
            ussd_code: maybe(value, "ussdCode", code)?,
            opening_hours: maybe(value, "openingHours", word)?.map(PersonalText::new),
            logo: None,
            state: PaymentBillerState::Active,
            amount_rule: PaymentAmountRule {
                kind: known!(rule, "kind", PaymentAmountRuleKind),
                minimum: bound("minimumMinor")?,
                maximum: bound("maximumMinor")?,
                partial_allowed: flag(rule, "partialAllowed")?,
                overpay_allowed: flag(rule, "overpayAllowed")?,
            },
            fields: each(value, "fields", field)?,
            // The institution has no connection to its own billers.
            reads_bill: false,
            returns_token: false,
            returns_official_receipt: false,
            name_check: false,
        },
    };
    let checked = check_biller(&found, PaymentBillerSource::Institution, languages);
    checked.is_ok().then_some(found)
}

/// The languages in which the institution serves, from its own document; none without one.
#[must_use]
pub fn languages(all: &Documents) -> Vec<String> {
    let own = documents(all, "institution").filter_map(|(_, own)| own.get("languages")?.as_array());
    let words = own.flatten().filter_map(Value::as_str);
    words.map(str::to_owned).collect()
}

/// Reads the documents `billers`; each has the languages of the institution.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if a document cannot be used, or if two billers have one
/// number on USSD.
pub fn billers(all: &Documents) -> Result<Vec<ImportedBiller>, StartFault> {
    let languages = languages(all);
    let read = documents(all, KIND).map(|(name, value)| biller(name, value, &languages));
    let found: Option<Vec<_>> = read.collect();
    let found = found.ok_or(StartFault::Serve(KIND))?;
    let mut seen = BTreeSet::new();
    let mut codes = found.iter().filter_map(|one| one.shown.ussd_code.as_ref());
    if codes.all(|code| seen.insert(code.as_str())) {
        Ok(found)
    } else {
        Err(StartFault::Serve(KIND))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::*;

    fn water() -> Value {
        json!({"kind": "bill", "currencyCode": "XAF", "category": "water", "region": "north",
            "names": [{"language": "en", "text": "City water"}], "ussdCode": "12",
            "amountRule": {"kind": "range", "minimumMinor": 100, "maximumMinor": 90_000,
                "partialAllowed": true, "overpayAllowed": false},
            "fields": [{"key": "meter", "labels": [{"language": "en", "text": "Meter"}],
                "type": "digits", "minLength": 8, "maxLength": 8, "checkRule": "luhn",
                "identifies": true}]})
    }

    fn read(all: &[(&str, &Value)]) -> Result<Vec<ImportedBiller>, StartFault> {
        let key = |name: &str| (KIND.to_owned(), name.to_owned());
        let all = all.iter().map(|(name, one)| (key(name), (*one).clone()));
        billers(&all.collect())
    }

    // Verifies: PMT-003.
    #[test]
    fn a_biller_with_a_wrong_rule_or_a_number_used_twice_is_refused() {
        let found = read(&[("water", &water())]).unwrap();
        assert_eq!(found.len(), 1);
        let faults = [
            ("/kind", json!("merchant")),
            ("/currencyCode", json!("francs")),
            ("/names", json!([])),
            ("/ussdCode", json!("abc")),
            ("/amountRule/kind", json!("any")),
            ("/amountRule/minimumMinor", json!(0)),
            ("/amountRule/maximumMinor", json!(99)),
            ("/amountRule/partialAllowed", json!("yes")),
            ("/fields/0/checkRule", json!("mod10")),
            ("/fields/0/checkRule", json!("prefix")),
            ("/fields/0/type", json!("choice")),
            ("/fields/0/minLength", json!(9)),
            ("/fields/0/identifies", json!(false)),
        ];
        for (place, wrong) in faults {
            let mut one = water();
            *one.pointer_mut(place).unwrap() = wrong;
            assert!(read(&[("water", &one)]).is_err(), "{place}");
        }
        assert!(read(&[("a", &water()), ("b", &water())]).is_err());
        let own = |languages: Value| {
            let own = (
                ("institution".to_owned(), "own".to_owned()),
                json!({"languages": languages}),
            );
            let one = ((KIND.to_owned(), "water".to_owned()), water());
            billers(&[own, one].into())
        };
        assert!(own(json!(["en"])).is_ok());
        assert!(own(json!(["en", "fr"])).is_err());
        let mut other = water();
        *other.pointer_mut("/ussdCode").unwrap() = json!("13");
        assert_eq!(read(&[("a", &water()), ("b", &other)]).unwrap().len(), 2);
    }
}
