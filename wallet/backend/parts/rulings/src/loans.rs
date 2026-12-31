// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The documents `loan_products` (`docs/modules/lending.md` §2.1): each holds either the versions
//! of the product that it is named after, or the rules of the decision.

use configuration::checks::Documents;
use kit_contract::Code;
use kit_money::{Currency, Ppm};
use kit_program::run::StartFault;
use lending::decision::{Field, Rule};
use lending::product::{Fee, FeeValue, GuarantorNeed, Product, asks_for_phone_data};
use lending::schedule::DayCount;
use lending::{LendingInterestMethod, LendingProductKind, LendingRhythm, LendingTermUnit};
use serde_json::Value;

use crate::{amount, count, documents, each, flag, ppm, word};

const KIND: &str = "loan_products";

/// What the documents say. The caps of the country are not in them.
#[derive(Clone, Debug, Default)]
pub struct Loans {
    /// Every version of every product.
    pub products: Vec<Product>,
    /// The version and the rules of the decision; without them nothing is lent.
    pub decision: Option<(u32, Vec<Rule>)>,
}

fn share(value: &Value, name: &str) -> Option<Ppm> {
    Ppm::new(ppm(value, name)?).ok()
}

fn small<T: TryFrom<u32>>(value: &Value, name: &str) -> Option<T> {
    count(value, name)?.try_into().ok()
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    (!text.is_empty()).then(|| text.to_owned())
}

/// The value of a code that the interface knows.
macro_rules! known {
    ($value:expr, $name:literal, $code:ty) => {{
        let word = $value.get($name)?.as_str()?;
        <$code>::ALL
            .iter()
            .copied()
            .find(|one| one.code() == word)?
    }};
}

fn fee(value: &Value) -> Option<Fee> {
    let paid = match (value.get("fixedMinor"), value.get("sharePpm")) {
        (Some(_), None) => FeeValue::Fixed(amount(value, "fixedMinor")?),
        (None, Some(_)) => FeeValue::Share(share(value, "sharePpm")?),
        _ => return None,
    };
    Some(Fee {
        value: paid,
        with_instalment: flag(value, "withInstalment")?,
    })
}

fn version(code: &str, value: &Value) -> Option<Product> {
    let level = |level: &Value| u8::try_from(level.as_u64()?).ok().filter(|l| *l <= 3);
    let found = Product {
        code: code.to_owned(),
        version: count(value, "version").filter(|version| *version > 0)?,
        open: flag(value, "open")?,
        kind: known!(value, "kind", LendingProductKind),
        currency: Currency::parse(&word(value, "currencyCode")?).ok()?,
        amount_min: amount(value, "amountMinMinor")?,
        amount_max: amount(value, "amountMaxMinor")?,
        term_min: count(value, "termMin")?,
        term_max: count(value, "termMax")?,
        term_unit: known!(value, "termUnit", LendingTermUnit),
        rhythm: known!(value, "rhythm", LendingRhythm),
        interest: known!(value, "interestMethod", LendingInterestMethod),
        yearly_rate: share(value, "yearlyRatePpm")?,
        fixed_fee: amount(value, "fixedFeeMinor")?,
        markup: share(value, "markupPpm")?,
        day_count: match value.get("dayCount")?.as_str()? {
            "actual_365" => DayCount::Actual365,
            "30_360" => DayCount::Thirty360,
            _ => return None,
        },
        fees: each(value, "fees", fee)?,
        penalty_daily: share(value, "penaltyDailyPpm")?,
        penalty_cap: share(value, "penaltyCapPpm")?,
        grace_days: small(value, "graceDays")?,
        islamic: flag(value, "islamic")?,
        cancellation_days: count(value, "cancellationDays")?,
        min_age: small(value, "minAge")?,
        levels: each(value, "levels", level)?,
        segments: each(value, "segments", text)?,
        channels: each(value, "channels", text)?,
        questions: each(value, "questions", text)?,
        exposure_group: word(value, "exposureGroup")?,
        exposure_max: amount(value, "exposureMaxMinor")?,
        interest_on_penalty: flag(value, "interestOnPenalty")?,
        single_decision_max: amount(value, "singleDecisionMaxMinor")?,
        partial_repayment: flag(value, "partialRepayment")?,
        advance_share: share(value, "advanceSharePpm")?,
        advance_max_days: small(value, "advanceMaxDays")?,
        guarantor: match value.get("guarantor")?.as_str()? {
            "none" => GuarantorNeed::None,
            "optional" => GuarantorNeed::Optional,
            "required" => GuarantorNeed::Required,
            _ => return None,
        },
    };
    let amounts = found.amount_min > 0 && found.amount_min <= found.amount_max;
    let terms = found.term_min > 0 && found.term_min <= found.term_max;
    let clean = !found.questions.iter().any(|code| asks_for_phone_data(code));
    (amounts && terms && clean).then_some(found)
}

fn bound(value: &Value, name: &str) -> Option<i64> {
    value.get(name)?.as_i64()
}

/// A rule bounds one permitted field on at least one side (LND-031).
fn rule(value: &Value) -> Option<Rule> {
    let field = word(value, "field").filter(|field| Field::parse(field).is_some())?;
    let reason = word(value, "reason").filter(|reason| Code::parse(reason).is_ok())?;
    let (least, most) = (bound(value, "least"), bound(value, "most"));
    let whole = ["least", "most"].into_iter().zip([least, most]);
    let whole = whole.fold(true, |all, (name, read)| {
        all && value.get(name).is_some() == read.is_some()
    });
    let bounded = match (least, most) {
        (None, None) => false,
        (Some(least), Some(most)) => least <= most,
        _ => true,
    };
    (whole && bounded).then_some(Rule {
        field,
        least,
        most,
        reason,
        refuses: flag(value, "refuses")?,
    })
}

fn decision(value: &Value) -> Option<(u32, Vec<Rule>)> {
    let rules = each(value, "rules", rule)?;
    let number = count(value, "version").filter(|version| *version > 0)?;
    (!rules.is_empty()).then_some((number, rules))
}

fn add(all: &mut Loans, name: &str, document: &Value) -> Option<()> {
    match (document.get("versions"), document.get("decision")) {
        (Some(_), None) => {
            let versions = each(document, "versions", |value| version(name, value))?;
            let rising = versions.is_sorted_by(|one, next| one.version < next.version);
            // The money of a loan stays in the currency in which its product began.
            let mut currencies = versions.iter().map(|one| one.currency);
            let first = currencies.next()?;
            let same = currencies.all(|currency| currency == first);
            (rising && same).then(|| all.products.extend(versions))
        }
        (None, Some(rules)) => {
            let rules = decision(rules)?;
            all.decision.replace(rules).is_none().then_some(())
        }
        _ => None,
    }
}

/// Reads the documents `loan_products`.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if a document cannot be used.
pub fn loans(all: &Documents) -> Result<Loans, StartFault> {
    let mut found = Loans::default();
    for (name, document) in documents(all, KIND) {
        add(&mut found, name, document).ok_or(StartFault::Serve(KIND))?;
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::*;

    fn product() -> Value {
        json!({"version": 1, "open": true, "kind": "instalment", "currencyCode": "XAF",
            "amountMinMinor": 10_000, "amountMaxMinor": 500_000, "termMin": 3, "termMax": 12,
            "termUnit": "months", "rhythm": "monthly", "interestMethod": "declining",
            "yearlyRatePpm": 240_000, "fixedFeeMinor": 0, "markupPpm": 0,
            "dayCount": "actual_365", "fees": [{"sharePpm": 10_000, "withInstalment": false}],
            "penaltyDailyPpm": 0, "penaltyCapPpm": 0, "graceDays": 3, "islamic": false,
            "cancellationDays": 14, "minAge": 18, "levels": [2, 3], "segments": ["retail"],
            "channels": ["app"], "questions": ["income"], "exposureGroup": "consumer",
            "exposureMaxMinor": 500_000, "interestOnPenalty": false,
            "singleDecisionMaxMinor": 100_000, "partialRepayment": true,
            "advanceSharePpm": 0, "advanceMaxDays": 0, "guarantor": "none"})
    }

    fn read(name: &str, document: Value) -> Result<Loans, StartFault> {
        let key = (KIND.to_owned(), name.to_owned());
        loans(&[(key, document)].into())
    }

    // Verifies: LND-002, CFG-001.
    #[test]
    fn a_product_with_one_wrong_member_refuses_the_document() {
        let found = read("classic", json!({"versions": [product()]})).unwrap();
        assert_eq!(found.products.len(), 1);
        assert!(found.decision.is_none());
        let faults = [
            ("/version", json!(0)),
            ("/kind", json!("gift")),
            ("/currencyCode", json!("francs")),
            ("/amountMinMinor", json!(0)),
            ("/amountMaxMinor", json!(9_999)),
            ("/termMin", json!(13)),
            ("/rhythm", json!("daily")),
            ("/yearlyRatePpm", json!(1_000_001)),
            ("/dayCount", json!("actual_360")),
            ("/fees/0", json!({"withInstalment": true})),
            (
                "/fees/0",
                json!({"fixedMinor": 1, "sharePpm": 1, "withInstalment": true}),
            ),
            ("/levels/0", json!(4)),
            ("/questions/0", json!("contact_list")),
            ("/interestOnPenalty", json!(null)),
            ("/guarantor", json!("maybe")),
        ];
        for (place, wrong) in faults {
            let mut one = product();
            *one.pointer_mut(place).unwrap() = wrong;
            assert!(
                read("classic", json!({"versions": [one]})).is_err(),
                "{place}"
            );
        }
        let mut other = product();
        *other.pointer_mut("/version").unwrap() = json!(2);
        *other.pointer_mut("/currencyCode").unwrap() = json!("ETB");
        for versions in [json!([product(), product()]), json!([product(), other])] {
            assert!(read("classic", json!({"versions": versions})).is_err());
        }
        assert!(read("classic", json!({"versions": []})).is_err());
    }

    // Verifies: LND-031, CFG-001.
    #[test]
    fn a_rule_on_a_protected_field_or_without_a_bound_is_refused() {
        let rule =
            |field: &str| json!({"field": field, "least": 18, "reason": "age", "refuses": true});
        let rules = |rules: Value| json!({"decision": {"version": 4, "rules": rules}});
        let found = read("decision", rules(json!([rule("age")]))).unwrap();
        assert_eq!(found.decision.unwrap().0, 4);
        let wrong = [
            json!([]),
            json!([rule("religion")]),
            json!([{"field": "age", "reason": "age", "refuses": true}]),
            json!([{"field": "age", "least": "18", "most": 90, "reason": "age", "refuses": true}]),
            json!([{"field": "age", "least": 9, "most": 8, "reason": "age", "refuses": true}]),
            json!([{"field": "age", "least": 9, "reason": "Too young", "refuses": true}]),
        ];
        for one in wrong {
            assert!(read("decision", rules(one.clone())).is_err(), "{one}");
        }
        let both = json!({"versions": [product()], "decision": {}});
        assert!(read("classic", both).is_err());
        let one = rules(json!([rule("age")]));
        let two = ["one", "two"].map(|name| ((KIND.to_owned(), name.to_owned()), one.clone()));
        assert!(loans(&two.into()).is_err());
    }
}
