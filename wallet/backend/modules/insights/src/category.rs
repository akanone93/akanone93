// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The category tree of insights.md §15, the rules of a country pack, which are data, and the
//! order in which they give a category (`INS-010`, `INS-012`, `INS-015`).

use std::collections::BTreeMap;

use kit_money::Money;

use crate::{Direction, Entry, EntryKind};

/// Main categories and their sub-categories.
pub const TREE: &[(&str, &[&str])] = &[
    (
        "income",
        &[
            "salary",
            "business",
            "transfers_in",
            "remittance",
            "benefits",
            "other_income",
        ],
    ),
    (
        "housing",
        &["rent", "repairs", "furnishings", "household_goods"],
    ),
    (
        "utilities",
        &[
            "electricity",
            "water",
            "gas_fuel",
            "internet",
            "airtime_data",
        ],
    ),
    ("food", &["groceries", "restaurants", "takeaway", "drinks"]),
    (
        "transport",
        &["public", "taxi", "fuel", "vehicle", "parking_tolls"],
    ),
    (
        "shopping",
        &["clothing", "electronics", "personal_care", "general"],
    ),
    ("health", &["pharmacy", "medical", "insurance_health"]),
    ("education", &["school_fees", "books", "courses"]),
    ("family", &["childcare", "support_sent", "gifts", "events"]),
    (
        "leisure",
        &["travel", "entertainment", "sport", "subscriptions"],
    ),
    ("giving", &["religious", "charity", "community_groups"]),
    (
        "finance",
        &[
            "loan_repayment",
            "savings",
            "fees",
            "taxes",
            "insurance_other",
        ],
    ),
    ("cash", &["withdrawal"]),
    (
        "other",
        &[
            "business_expense",
            "government",
            "transfers_out",
            "uncategorised",
        ],
    ),
];

pub(crate) const CASH: &str = "cash.withdrawal";
const UNKNOWN: &str = "other.uncategorised";

/// Whether the code is a sub-category of the tree.
pub(crate) fn exists(code: &str) -> bool {
    code.split_once('.').is_some_and(|(main, sub)| {
        TREE.iter()
            .any(|(m, subs)| *m == main && subs.contains(&sub))
    })
}

/// Whether the code is a main category of the tree.
pub(crate) fn is_main(code: &str) -> bool {
    TREE.iter().any(|(main, _)| *main == code)
}

/// Income stands only for money that comes in.
pub(crate) fn fits(code: &str, direction: Direction) -> bool {
    exists(code) && (direction == Direction::In || !code.starts_with("income."))
}

/// `insight.categoryRules`, as a country pack delivers them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CategoryRules {
    /// The version; each change has a new one.
    pub version: u32,
    /// Category by movement type.
    pub movement_types: BTreeMap<String, String>,
    /// Category by merchant category.
    pub merchant_categories: BTreeMap<String, String>,
    /// Category by kind of biller.
    pub biller_kinds: BTreeMap<String, String>,
    /// Category by kind of payee.
    pub payees: BTreeMap<String, String>,
    /// Category by a word of the label, in lower case.
    pub words: BTreeMap<String, String>,
}

/// An entry of the delivered test set with its right category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// The entry.
    pub entry: Entry,
    /// The category that is right.
    pub category: String,
}

impl CategoryRules {
    fn tables(&self) -> [&BTreeMap<String, String>; 5] {
        [
            &self.movement_types,
            &self.merchant_categories,
            &self.biller_kinds,
            &self.payees,
            &self.words,
        ]
    }

    /// Whether every rule names a category of the tree.
    pub(crate) fn valid(&self) -> bool {
        self.version > 0 && self.tables().iter().all(|t| t.values().all(|c| exists(c)))
    }

    /// The category of an entry without a choice of the customer, and what gave it. A rule
    /// whose category does not fit the direction is passed over.
    pub(crate) fn classify<'a>(&'a self, entry: &Entry) -> (&'a str, &'static str) {
        if entry.kind == EntryKind::CashWithdrawal {
            return (CASH, "type");
        }
        let fit = |category: Option<&'a String>| {
            category
                .map(String::as_str)
                .filter(|c| fits(c, entry.direction) && *c != CASH)
        };
        let by_word = || {
            let label = entry.label.as_deref().unwrap_or_default().to_lowercase();
            label
                .split(|c: char| !c.is_alphanumeric())
                .find_map(|word| fit(self.words.get(word)))
        };
        let by = |table: &'a BTreeMap<String, String>, key: Option<&String>| {
            fit(key.and_then(|key| table.get(key)))
        };
        by(&self.movement_types, Some(&entry.movement_type))
            .map(|c| (c, "type"))
            .or_else(|| {
                by(&self.merchant_categories, entry.merchant_category.as_ref())
                    .map(|c| (c, "merchant_category"))
            })
            .or_else(|| {
                by(&self.biller_kinds, entry.biller_kind.as_ref()).map(|c| (c, "biller_kind"))
            })
            .or_else(|| by(&self.payees, entry.payee.as_ref()).map(|c| (c, "payee")))
            .or_else(|| by_word().map(|c| (c, "words")))
            .unwrap_or((UNKNOWN, "default"))
    }

    /// The value of the test set that gets its right category, and the whole value.
    pub(crate) fn tried(&self, samples: &[Sample]) -> Option<(i64, i64)> {
        samples
            .iter()
            .try_fold((0_i64, 0_i64), |(correct, total), sample| {
                let value = Money::minor_units(sample.entry.amount).checked_abs()?;
                let right = self.classify(&sample.entry).0 == sample.category;
                let correct = if right {
                    correct.checked_add(value)?
                } else {
                    correct
                };
                Some((correct, total.checked_add(value)?))
            })
    }
}
