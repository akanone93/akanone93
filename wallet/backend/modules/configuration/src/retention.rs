// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The document `retention`: how long each category of data is kept, from which event on, and
//! what happens then. The law of the country pack counts in years; a period below it refuses
//! the document (`CNS-065`).

use std::collections::BTreeSet;

use kit_contract::Code;
use serde_json::Value;

use crate::checks::Documents;

/// The kind of this document.
pub const KIND: &str = "retention";

/// The categories that a law of the country pack asks to keep, with its key.
const LAWS: [(&str, &str); 4] = [
    ("movements", "retention.transactions"),
    ("identity_documents", "retention.identity"),
    ("logs", "retention.logs"),
    ("cases", "retention.complaints"),
];
/// A year of a law with its leap day: a period is never a day too short.
const YEAR: u32 = 366;

/// How long one category is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// The category.
    pub category: String,
    /// The days after the event.
    pub period_days: u32,
    /// The event at which the period begins.
    pub start_event: String,
    /// `delete`, `anonymise` or `erase_party`.
    pub action: String,
    /// The key of the law that asks for the minimum.
    pub law: Option<&'static str>,
    /// The minimum of the law in days; 0 where no law asks for keeping.
    pub minimum_days: u32,
}

fn rule(value: &Value, years: &impl Fn(&str) -> Option<u32>) -> Option<Rule> {
    let text = |name: &str| value.get(name)?.as_str().map(str::to_owned);
    let category = text("category")?;
    let law = LAWS.iter().find(|(of, _)| *of == category);
    let law = law.and_then(|(_, key)| Some((*key, years(key)?.checked_mul(YEAR)?)));
    let period_days = u32::try_from(value.get("periodDays")?.as_u64()?).ok()?;
    let action = text("action")?;
    // Booked movements are never deleted, and only papers on the identity end with the person.
    let fits = match category.as_str() {
        "movements" => action == "anonymise",
        "identity_documents" => matches!(action.as_str(), "delete" | "erase_party"),
        _ => action == "delete",
    };
    let minimum_days = law.map_or(0, |(_, days)| days);
    (fits && period_days >= minimum_days.max(1)).then_some(Rule {
        period_days,
        start_event: Code::parse(&text("startEvent")?).ok()?.as_str().to_owned(),
        action,
        law: law.map(|(key, _)| key),
        minimum_days,
        category,
    })
}

/// The rules of a release, where `years` gives the value of a law of its country pack. None
/// where it has no such document: then nothing is ever deleted (`CNS-061`).
#[must_use]
pub fn rules(all: &Documents, years: impl Fn(&str) -> Option<u32>) -> Option<Vec<Rule>> {
    let mut documents = all.iter().filter(|((kind, _), _)| kind == KIND);
    let Some((_, document)) = documents.next() else {
        return Some(Vec::new());
    };
    let found = document.get("rules")?.as_array()?.iter();
    let found: Vec<Rule> = found.map(|one| rule(one, &years)).collect::<Option<_>>()?;
    let named: BTreeSet<&str> = found.iter().map(|one| one.category.as_str()).collect();
    (named.len() == found.len() && documents.next().is_none()).then_some(found)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "a test fails loudly"
    )]

    use serde_json::json;

    use super::*;

    fn read(rules_of: &Value, years: u32) -> Option<Vec<Rule>> {
        let key = (KIND.to_owned(), "main".to_owned());
        let all = [(key, json!({"rules": rules_of}))].into_iter().collect();
        rules(&all, |key| {
            (key == "retention.transactions").then_some(years)
        })
    }

    // Verifies: CNS-065, CFG-113.
    // Key: retention.transactions.
    #[test]
    fn no_document_keeps_data_for_less_than_the_law_asks() {
        let one = |category: &str, days: u32| {
            let action = if category == "movements" {
                "anonymise"
            } else {
                "delete"
            };
            json!({"category": category, "periodDays": days, "startEvent": "booked",
                "action": action})
        };
        assert_eq!(read(&json!([one("movements", 3_659)]), 10), None);
        let kept = read(&json!([one("movements", 3_660)]), 10).unwrap();
        assert_eq!(kept[0].minimum_days, 3_660);
        assert_eq!(kept[0].law, Some("retention.transactions"));
        // Another law makes the same document too short.
        assert_eq!(read(&json!([one("movements", 3_660)]), 11), None);
        let free = read(&json!([one("marketing", 30)]), 10).unwrap();
        assert_eq!((free[0].minimum_days, free[0].law), (0, None));
        for wrong in [
            json!([one("marketing", 0)]),
            json!([one("marketing", 30), one("marketing", 31)]),
            json!([{"category": "marketing", "periodDays": 30, "action": "delete"}]),
            json!([{"category": "marketing", "periodDays": 30, "startEvent": "two words",
                "action": "delete"}]),
            json!([{"category": "movements", "periodDays": 9_999, "startEvent": "booked",
                "action": "delete"}]),
        ] {
            assert_eq!(read(&wrong, 10), None, "{wrong}");
        }
        assert_eq!(rules(&Documents::new(), |_| None), Some(Vec::new()));
    }
}
