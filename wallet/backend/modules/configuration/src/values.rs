// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The order of values: country pack, institution, product, customer (CFG-020 to 023).

use core::future::Future;
use core::pin::Pin;
use std::collections::BTreeSet;

use kit_ids::PartyId;

use serde_json::Value;

use crate::keys::known;
pub use crate::pack::Pack;
use crate::settings;

/// An answer of the owner of a customer's values.
pub type Chosen<'a> = Pin<Box<dyn Future<Output = Result<Option<Value>, Unanswered>> + Send + 'a>>;

/// The owner of the values did not answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unanswered;

/// The values that customers chose for themselves, kept by the owner modules.
pub trait PersonValues: Send + Sync {
    /// What this person chose for a key, or nothing.
    fn value<'a>(&'a self, party: PartyId, key: &'a str, product: Option<&'a str>) -> Chosen<'a>;
}

/// What a value is and what stricter means for it (countries/README §6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// A whole number; a lower level may only lower it.
    Max,
    /// A whole number; a lower level may only raise it.
    Min,
    /// Only the value of the higher level.
    Fixed,
    /// A list to which a lower level may only add.
    MayAdd,
    /// A text that every level may choose.
    Free,
}

/// A level below the country pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The country pack.
    Country,
    /// The institution.
    Institution,
    /// A product.
    Product,
    /// A customer.
    Customer,
}

/// The rule of a key and whether a customer may set it; nothing for an unknown key.
#[must_use]
pub fn rule(key: &str) -> Option<(Rule, bool)> {
    let of_module = || settings::known(key).then_some((Rule::Free, false));
    known(key).map(|k| (k.rule, k.customer)).or_else(of_module)
}

/// One value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    /// A whole number, money in minor units.
    Number(i64),
    /// Yes or no.
    Flag(bool),
    /// A code.
    Code(String),
    /// A set of codes.
    List(BTreeSet<String>),
    /// A table, in its canonical text; only an equal one is as strict.
    Table(String),
}

impl Setting {
    /// Reads a value in the form that fits the rule of its key; nothing outside its range.
    #[must_use]
    pub fn read(rule: Rule, value: &Value) -> Option<Self> {
        let number = |v: &Value| match v {
            Value::String(text) => text.parse().ok(),
            other => other.as_i64(),
        };
        match (rule, value) {
            (Rule::Max | Rule::Min, v) => number(v).filter(|n| *n >= 0).map(Self::Number),
            (Rule::Fixed, Value::Bool(flag)) => Some(Self::Flag(*flag)),
            (Rule::Fixed, Value::Number(n)) => n.as_i64().map(Self::Number),
            (Rule::Fixed | Rule::Free, Value::String(code)) => Some(Self::Code(code.clone())),
            (Rule::Fixed, v @ Value::Object(_)) => Some(Self::Table(crate::json::canonical(v))),
            (Rule::Fixed | Rule::MayAdd, Value::Array(items)) => Some(Self::List(
                items
                    .iter()
                    .map(|i| {
                        i.as_str()
                            .map_or_else(|| crate::json::canonical(i), str::to_owned)
                    })
                    .collect(),
            )),
            _ => None,
        }
    }

    /// Whether this value is at least as strict as the higher one.
    #[must_use]
    pub fn keeps(&self, rule: Rule, higher: &Self) -> bool {
        match (rule, self, higher) {
            (Rule::Max, Self::Number(low), Self::Number(high)) => low <= high,
            (Rule::Min, Self::Number(low), Self::Number(high)) => low >= high,
            (Rule::Free, _, _) => true,
            (Rule::Fixed, low, high) | (_, low @ Self::Table(_), high) => low == high,
            (Rule::MayAdd, Self::List(low), Self::List(high)) => low.is_superset(high),
            _ => false,
        }
    }

    /// The value as text for a refusal or an answer.
    #[must_use]
    pub fn json(&self) -> Value {
        match self {
            Self::Number(n) => Value::from(*n),
            Self::Flag(f) => Value::from(*f),
            Self::Code(c) => Value::from(c.as_str()),
            Self::Table(t) => serde_json::from_str(t).unwrap_or(Value::Null),
            Self::List(l) => l.iter().cloned().collect::<Vec<_>>().into(),
        }
    }
}

/// A value of a country pack from a date on.
#[derive(Clone, Debug)]
pub struct PackValue {
    /// The value.
    pub value: Setting,
    /// The unit, as `minor:` and the code of a currency.
    pub unit: String,
    /// Date from which it applies, `YYYY-MM-DD`; empty where unknown, then it applies.
    pub from: String,
    /// Whether a person has confirmed it, with role and day.
    pub verified: bool,
    /// Title, section and day of reading of the source.
    pub source: (String, String, String),
}

/// The value that counts and where it comes from.
#[derive(Clone, Debug)]
pub struct Effective {
    /// The value.
    pub value: Setting,
    /// The level that decided.
    pub origin: Level,
    /// The value of each level that has one.
    pub bounds: Vec<(Level, Setting)>,
    /// Levels whose value is not allowed any more; the stricter one applies (CFG-023).
    pub not_allowed: Vec<Level>,
}

/// Resolves a key from the values of the levels, highest first. A value of a lower level
/// counts only where it is at least as strict.
#[must_use]
pub fn resolve(
    rule: Rule,
    levels: impl IntoIterator<Item = (Level, Setting)>,
) -> Option<Effective> {
    let mut levels = levels.into_iter();
    let (origin, value) = levels.next()?;
    let mut found = Effective {
        bounds: vec![(origin, value.clone())],
        value,
        origin,
        not_allowed: Vec::new(),
    };
    for (level, value) in levels {
        found.bounds.push((level, value.clone()));
        if !value.keeps(rule, &found.value) {
            found.not_allowed.push(level);
        } else if value != found.value {
            found.value = value;
            found.origin = level;
        }
    }
    Some(found)
}
